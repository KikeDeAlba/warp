# Tech Spec: Agent workspace
Product spec: [`product.md`](product.md)

## Context
Facts this design relies on (verified on `develop` at `89fe2daa7`; items still marked **verify** are left to the part that owns them):
- Every terminal pane, new or restored, is created through `PaneGroup::create_session` (`app/src/pane_group/mod.rs:6111`), which already derives env from the pane uuid via `add_session_focus_env_vars` (`crates/warp_terminal/src/focus_env.rs:16`, `WARP_TERMINAL_SESSION_UUID` as unhyphenated hex). Callers: template `:1394` (passes `HashMap::new()`), restore `:1697` (passes `HashMap::new()`), `initial_single_terminal_pane` `:3409`, conversation restore `:6577`, `create_terminal_pane_data` `:6696`.
- `terminal_panes.uuid` is stable across restore; new panes use `Uuid::new_v4()`. Caller env wins over Warp's overlay (`crates/warp_terminal/src/local_tty/unix.rs:481`); the persistent-session daemon receives the full `PtyOptions`.
- `PaneTemplateType::PaneTemplate { cwd, commands, is_focused, pane_mode, shell }` (`app/src/launch_configs/launch_config.rs:192`, untagged serde, also used by launch configs). The template path runs `commands` with `set_pending_command_queue` after the shell starts.
- `WorkspaceAction::AddDefaultTab` (`app/src/workspace/view.rs:24347`) switches on `AISettings::default_session_mode` (`app/src/settings/ai.rs:2304`), which keeps `Terminal`/`TabConfig` with AI off. `toggle_tab_configs_menu` (`view.rs:~7233`, private) opens `unified_new_session_menu_items` (`view.rs:6959`) anchored to the `+` button with the first item selected.
- The Features page default-mode dropdown iterates `DefaultSessionMode::iter()` and is **disabled when AI is off** (`app/src/settings_view/features_page.rs:3740-3765`).
- Settings pages: `SettingsSection` (`app/src/settings_view/mod.rs:312`), `slug`/`from_slug` (`:400-450`), `SettingsAction` (`:991`), page construction (`:1240-1290`), `settings_pages` vector (`:1375`), nav umbrellas (`:1406`). Agents-umbrella pages gate on `FeatureFlag::AgentMode`; ours must not.
- Settings groups: `define_settings_group!` / `maybe_define_setting!` (`app/src/settings/code.rs`, `app/src/settings/privacy.rs:122` for `Vec<struct>`), registered in `app/src/settings/init.rs:60+`.
- `warp_core::paths::warp_home_config_dir()` resolves to `~/.warp-oss` on the OSS channel (per channel/profile). All paths below are relative to it; nothing hardcodes `.warp-oss`.
- Detection: `resolve_executable_in_path` (`crates/warp_util/src/path.rs:1014`) with `LocalShellState::get_interactive_path_env_var` (async; pattern `app/src/terminal/local_tty/docker_sandbox.rs:17`). `CLIAgent` (`app/src/terminal/cli_agent.rs:162`) maps prefixes (`claude`, `codex`, `opencode`, `gemini`, `agy`, `agent`).
- gaze `--json` envelope observed today: `{"ok":true,"command":"search","schemaVersion":1,"generatedAt":"…","meta":{…},"data":…}`.
- Persistence: `TerminalPaneSnapshot.llm_model_override` (`app/src/app_state.rs:206`) / `crates/persistence/src/schema.rs:410`, migrations in `crates/persistence/migrations/`.

## Decisions
1. **Session = terminal pane.** `GAZE_SESSION_ID` is the pane's `terminal_panes.uuid` in hyphenated lowercase. "Per tab" in the UI means the tab's focused pane; single-pane tabs (the normal agent case) behave exactly per tab. Rejected: a tab-level id (no stable persisted tab uuid exists, and two panes in one tab can run two agents).
2. **One hook in `create_session`** injects the env for every pane; intent (account, agent, brains) is pre-registered in a singleton model keyed by session id before `create_session` runs. Rejected: threading a new parameter through the 5 callers (conflicts with every parallel part).
3. **New-tab launch goes through the template path** (`PaneTemplateType` gains an optional `workspace` field), reusing command queueing and fixing the template env hole. Rejected: a new `PanesLayout` variant (more surface) and reserved env keys as an intent envelope (leaks implementation into the user's shell).
4. **Brains file semantics: the file is the only source of brains; missing file or `[]` = no brain (no memory). No Automatic mode, no global brain, no groups.** `GAZE_BRAINS_FILE` is always set.
5. **Feature flag `FeatureFlag::AgentWorkspace`**, enabled in the fork's `RELEASE_FLAGS`. Off = upstream behavior (no env injection, no pages, no Chooser) and `agent_workspace::init` registers no models (only `AgentWorkspaceSettings` stays registered with the other settings). A restored pane without a live binding (flag off) saves its stored `terminal_panes.agent_workspace` value verbatim, never `NULL`.
6. **gaze is a subprocess** with `--json`, run off the main thread with a timeout; Warp never links gaze code.

## Proposed changes

### 1. Module layout (`app/src/agent_workspace/`)
```
agent_workspace/
  mod.rs              [S] pub mods, init(ctx), FeatureFlag check helper `is_enabled()`
  ids.rs              [S] SessionId, AccountName, BrainName, BuiltinAgent, AgentId (+ ids_tests.rs)
  paths.rs            [S] WorkspacePaths (+ paths_tests.rs)
  settings.rs         [S] AgentWorkspaceSettings + serde types (CustomAgent, RulesTarget, SubagentTarget)
  fs_util.rs          [S] write_atomic(path, bytes, mode), ensure_private_dir(path) (+ tests)
  env/mod.rs          [S] build_session_env, apply_session_env (+ mod_tests.rs)
  session/mod.rs      [S] AgentWorkspaceModel (bindings), PaneBinding, events (+ mod_tests.rs)
  workspace_actions.rs[S] AgentWorkspaceAction + dispatcher to new_tab / brains
  gaze/mod.rs         [S] GazeClient, GazeAvailability, GazeError
  gaze/types.rs       [S] JSON contract types (section 5) (+ types_tests.rs with fixtures)
  gaze/runner.rs      [S] resolve binary, spawn, timeout, envelope parsing
  gaze/setup.rs       [A] setup()
  gaze/brain.rs       [D] brain_ls/create/rename/rm/merge
  gaze/pending.rs     [D] pending_ls/assign/discard
  accounts/mod.rs     [A] AccountStore (singleton) — stubbed by S
  accounts/fs.rs      [A] create/rename/trash on disk (+ fs_tests.rs)
  agents/mod.rs       [A] AgentRegistry (singleton): detected + custom launchers — stubbed by S
  agents/detect.rs    [A] async detection (+ detect_tests.rs)
  rules/mod.rs        [B] RulesSync (singleton) — stubbed by S
  rules/render.rs     [B] render_for_agent (+ render_tests.rs)
  rules/managed_block.rs [B] apply_managed_block (+ managed_block_tests.rs)
  rules/targets.rs    [B] destination resolution (+ targets_tests.rs)
  subagents/mod.rs    [B] SubagentSync (singleton) — stubbed by S
  subagents/source.rs [B] parse source md + frontmatter (+ source_tests.rs)
  subagents/claude.rs, codex.rs, opencode.rs, antigravity.rs [B] (+ *_tests.rs)
  subagents/manifest.rs [B] ownership manifest (+ tests)
  new_tab/mod.rs      [C] menu_items, open_chooser, handle — stubbed by S
  new_tab/launch.rs   [C] LaunchSpec -> PaneTemplateType (+ launch_tests.rs)
  brains/mod.rs       [D] BrainsModel (singleton: brain list cache, pending, availability) — stubbed by S
  brains/session_file.rs [D] SessionFileWriter, read/parse (+ session_file_tests.rs)
  brains/lifecycle.rs [D] create/update/delete/GC (+ lifecycle_tests.rs)
  brains/tab_menu.rs  [D] tab_menu_items, handle — stubbed by S
```
Settings pages (`app/src/settings_view/agent_workspace/`): `mod.rs` [S], `accounts_page.rs` + `account_name_modal.rs` [A], `agents_page.rs` + `custom_agent_modal.rs` [A], `rules_page.rs` [B], `subagents_page.rs` [B], `brains_page.rs` + `brain_merge_modal.rs` + `brain_name_modal.rs` [D]. S creates every file listed here (stubs where owned by A–D) so `mod.rs` never changes again.

Dependency graph (arrows = "uses"; only S-owned modules are shared):
```mermaid
graph LR
  env --> ids & paths & settings & session
  session --> ids
  accounts --> paths & ids & gaze
  agents --> ids & settings
  rules --> accounts & paths & settings & fs_util
  subagents --> accounts & paths & settings & fs_util
  new_tab --> agents & accounts & session & ids
  brains --> session & gaze & paths & fs_util
```
B, C and D depend on A only through the `AccountStore` / `AgentRegistry` API that S stubs (empty lists), so they compile and test with fakes before A lands.

#### Public types (fixed by S)
```rust
// ids.rs
pub struct SessionId(pub Uuid);                 // Display = hyphenated lowercase
impl SessionId { pub fn from_pane_uuid(bytes: &[u8]) -> Option<Self>; }
pub struct AccountName(String);                 // ^[a-z0-9][a-z0-9._-]{0,63}$, not "." / "..", not ".trash"
pub struct BrainName(String);                   // ^[a-z0-9][a-z0-9._-]{0,63}$
pub enum BuiltinAgent { Claude, Codex, OpenCode, Cursor, Antigravity, Gemini }
impl BuiltinAgent {
    pub fn executable(self) -> &'static str;    // claude, codex, opencode, agent, agy, gemini
    pub fn display_name(self) -> &'static str;
    pub fn launch_command(self) -> &'static str;// same as executable in v1
    pub fn account_env(self) -> Option<(&'static str, &'static str)>; // Claude: ("CLAUDE_CONFIG_DIR","claude"), Codex: ("CODEX_HOME","codex"), others None
    pub fn cli_agent(self) -> CLIAgent;
    pub fn settings_key(self) -> &'static str;  // "claude", "codex", "opencode", "cursor", "antigravity", "gemini"
}
pub enum AgentId { Builtin(BuiltinAgent), Custom(String /* CustomAgent::id */) }

// paths.rs
pub struct WorkspacePaths { root: PathBuf }     // root = warp_home_config_dir()
impl WorkspacePaths {
    pub fn from_app() -> Option<Self>;
    pub fn accounts_dir(&self) -> PathBuf;                        // <root>/accounts
    pub fn account_dir(&self, a: &AccountName) -> PathBuf;
    pub fn accounts_trash_dir(&self) -> PathBuf;                  // <root>/accounts/.trash
    pub fn rules_source(&self) -> PathBuf;                        // <root>/rules/RULES.md
    pub fn subagents_source_dir(&self) -> PathBuf;                // <root>/agents
    pub fn brain_sessions_dir(&self) -> PathBuf;                  // <root>/brain_sessions
    pub fn brain_session_file(&self, id: SessionId) -> PathBuf;   // <root>/brain_sessions/<uuid>.json
    pub fn sync_state_dir(&self) -> PathBuf;                      // <root>/state/agent_workspace (manifests, last results)
    pub fn antigravity_plugin_dir(&self) -> PathBuf;              // <root>/build/antigravity-plugin
}

// session/mod.rs
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PaneBinding {
    pub account: Option<AccountName>,
    pub agent: Option<AgentId>,
    pub brains: Vec<BrainName>,   // empty = no memory
    pub extra_env: BTreeMap<String, String>, // custom agent static env
}
pub struct AgentWorkspaceModel { bindings: HashMap<SessionId, PaneBinding> } // SingletonEntity
impl AgentWorkspaceModel {
    pub fn bind(&mut self, id: SessionId, binding: PaneBinding, ctx: &mut ModelContext<Self>);
    pub fn binding(&self, id: SessionId) -> Option<&PaneBinding>;
    pub fn binding_or_default(&mut self, id: SessionId, ctx: &mut ModelContext<Self>) -> PaneBinding; // defaults from settings
    pub fn set_brains(&mut self, id: SessionId, brains: Vec<BrainName>, ctx: &mut ModelContext<Self>);
    pub fn unbind(&mut self, id: SessionId, ctx: &mut ModelContext<Self>);
    pub fn sessions_using_account(&self, a: &AccountName) -> usize;
    pub fn sessions_using_brain(&self, b: &BrainName) -> usize;
    pub fn iter(&self) -> impl Iterator<Item = (&SessionId, &PaneBinding)>;
}
pub enum AgentWorkspaceEvent { Bound(SessionId), BrainsChanged(SessionId), Unbound(SessionId) }

// workspace_actions.rs
pub enum AgentWorkspaceAction { NewTab(new_tab::LaunchSpec), Brains(brains::BrainsTabAction) }
pub fn handle(workspace: &mut Workspace, action: &AgentWorkspaceAction, ctx: &mut ViewContext<Workspace>);

// new_tab (C), stub signatures by S
pub struct LaunchSpec { pub agent: AgentId, pub account: Option<AccountName> }
pub fn menu_items(ctx: &AppContext) -> Vec<MenuItem<WorkspaceAction>>;
pub fn open_chooser(workspace: &mut Workspace, ctx: &mut ViewContext<Workspace>);
pub fn handle(workspace: &mut Workspace, spec: &LaunchSpec, ctx: &mut ViewContext<Workspace>);

// accounts (A), stub by S
pub struct Account { pub name: AccountName, pub dir: PathBuf, pub has_claude: bool, pub has_codex: bool, pub setup: SetupStatus }
pub enum SetupStatus { Unknown, Running, Done, Failed(String), GazeMissing }
pub struct AccountStore; // SingletonEntity
impl AccountStore { pub fn accounts(&self) -> &[Account]; pub fn get(&self, n: &AccountName) -> Option<&Account>; pub fn reload(&mut self, ctx); }
pub enum AccountStoreEvent { AccountsChanged }

// agents (A), stub by S
pub struct Launcher { pub id: AgentId, pub display_name: String, pub command: String, pub supports_accounts: bool, pub executable: Option<PathBuf> }
pub struct AgentRegistry; // SingletonEntity
impl AgentRegistry { pub fn launchers(&self, ctx: &AppContext) -> Vec<Launcher> /* found + enabled, menu order */; pub fn detection(&self) -> &HashMap<BuiltinAgent, DetectionState>; pub fn redetect(&mut self, ctx); }
pub enum DetectionState { Pending, Found(PathBuf), NotFound }
pub enum AgentRegistryEvent { Changed }

// brains (D), stub by S
pub enum BrainsTabAction { Toggle { session: SessionId, brain: BrainName }, UnloadAll { session: SessionId }, OpenSettings }
pub fn tab_menu_items(session: Option<SessionId>, ctx: &AppContext) -> Vec<MenuItem<WorkspaceAction>>;
```

#### Skeleton commit `S` (one developer, before A–D; ~1 day)
Branch `feature/agent-workspace` from `develop`; A–D branch from it after S is merged/pushed. S implements fully: `ids`, `paths`, `settings`, `fs_util`, `env`, `session`, `gaze/{mod,types,runner}`, `workspace_actions`, with their unit tests. Everything else is a compiling stub (empty lists, no-op handlers, empty pages). S edits every shared file once:

| Shared file | Change by S | Later touched by |
|---|---|---|
| `app/src/lib.rs` | `mod agent_workspace;` | nobody |
| `crates/warp_core/src/features.rs` | `FeatureFlag::AgentWorkspace` (+ `RELEASE_FLAGS`) | nobody |
| `app/src/settings/init.rs` | `AgentWorkspaceSettings::register(ctx)` | nobody |
| app init (`app/src/lib.rs:2384`, next to `CLIAgentSessionsModel`) | `agent_workspace::init(ctx)` registers all singleton models | nobody |
| `app/src/settings_view/mod.rs` | 5 `SettingsSection` variants (`WorkspaceAccounts`, `WorkspaceAgents`, `WorkspaceBrains`, `WorkspaceRules`, `WorkspaceSubagents`), `Display`/`slug`/`from_slug` ("Accounts", "Agents", "Brains", "Rules", "Subagents"; confirmed unique: umbrella labels are not slugs and `mod_tests.rs` requires slug == Display), 5 `SettingsAction` variants, `init_actions_from_parent_view` calls, view construction + `SettingsPage::new`, umbrella `SettingsUmbrella::new("Agent workspace", [...])` after "Agents"; `SettingsViewEvent::OpenAgentWorkspaceFile(PathBuf)` and its forwarding (same path as `OpenCustomRouterFile`: page event -> `SettingsView` handler `settings_view/mod.rs:1943` -> `Workspace` handler `workspace/view.rs:15495`) | nobody |
| `app/src/settings_view/agent_workspace/*` | all files, stubs | A, B, D (own files only) |
| `app/src/workspace/action.rs` | `WorkspaceAction::AgentWorkspace(AgentWorkspaceAction)` | nobody |
| `app/src/workspace/view.rs` | (a) match arm delegating to `agent_workspace::workspace_actions::handle`; (b) in `unified_new_session_menu_items`, right after the Terminal item: `if agent_workspace::is_enabled() { menu_items.extend(agent_workspace::new_tab::menu_items(ctx)); }`; (c) `AddDefaultTab` arm `DefaultSessionMode::Chooser => agent_workspace::new_tab::open_chooser(self, ctx)`; (d) `toggle_tab_configs_menu` → `pub(crate)`; (e) handler for `OpenAgentWorkspaceFile` using `open_file_with_target` like `create_and_open_new_tab_config` | nobody |
| `app/src/settings/ai.rs` | `DefaultSessionMode::Chooser` (`display_name` "Ask (chooser)", serde `chooser`); `default_session_mode()` keeps it when `FeatureFlag::AgentWorkspace` is on, else `Terminal`; all exhaustive matches updated (`ai.rs`, `view.rs:7xxx`/`10795`/`27481`, `app_menus.rs`, confirmed exhaustive sites: `ai.rs:2304`, `workspace/view.rs:24347` (`AddDefaultTab`); `features_page.rs:3761` filters by value) | C (dropdown only, in features_page.rs) |
| `app/src/launch_configs/launch_config.rs` | `PaneTemplate { …, #[serde(default, skip_serializing_if = "Option::is_none")] workspace: Option<PaneWorkspaceSpec> }`; constructors in `launch_config.rs` (2) and `tab_configs/tab_config.rs` (2) set `None`; tests updated | nobody |
| `app/src/pane_group/mod.rs` | (a) in `create_session` after `add_session_focus_env_vars`: `agent_workspace::env::apply_session_env(&mut env_vars, terminal_session_uuid, ctx);` (b) template path `:1371-1400`: destructure `workspace`, `if let Some(spec) = workspace { bind(...) }`, and pass `spec.extra_env` instead of `HashMap::new()` | D (restore hunk `:1697`, snapshot construction `:2180`, pane-close hook) |
| `app/src/tab.rs` | in `modify_tab_menu_items`: `items.extend(agent_workspace::brains::tab_menu_items(focused_session_id, ctx))` behind the flag | nobody |

`PaneWorkspaceSpec { account: Option<AccountName>, agent: Option<AgentId>, brains: Option<Vec<BrainName>> /* None = use default_brains */, extra_env: BTreeMap<String,String> }` lives in `session/mod.rs` (`From<PaneWorkspaceSpec> for PaneBinding`).

After S, the parts own disjoint files:
- **A (accounts + agents):** `agent_workspace/accounts/**`, `agent_workspace/agents/**`, `agent_workspace/gaze/setup.rs`, `settings_view/agent_workspace/{accounts_page,account_name_modal,agents_page,custom_agent_modal}.rs`.
- **B (rules + subagents):** `agent_workspace/rules/**`, `agent_workspace/subagents/**`, `settings_view/agent_workspace/{rules_page,subagents_page}.rs`.
- **C (new-tab chooser):** `agent_workspace/new_tab/**`, `app/src/settings_view/features_page.rs` (dropdown enabled with AI off, filter `Agent`/`CloudAgent` when AI off, include `Chooser` only with the flag).
- **D (brains per tab):** `agent_workspace/brains/**`, `agent_workspace/gaze/{brain,pending}.rs`, `settings_view/agent_workspace/{brains_page,brain_merge_modal,brain_name_modal}.rs`, `app/src/app_state.rs`, `crates/persistence/**` (migration, `schema.rs`, model struct), the SQLite read/write of terminal panes (`app/src/persistence/sqlite.rs:1264` write, `:2250` read; `crates/persistence/src/model.rs:430,608`), `pane_group/mod.rs` restore + snapshot hunks, pane-close hook (`TerminalPane::detach` with `DetachType::Closed`, `app/src/pane_group/pane/terminal_pane.rs:414`; so `terminal_pane.rs` is a D file), `app/src/root_view.rs` (GC next to `prune_persistent_sessions`).

Only D and S touch `pane_group/mod.rs`, at different hunks and in sequence. No two of A–D share a file.

#### What S actually landed (binding for A–D)
- Flag: `FeatureFlag::AgentWorkspace` in `crates/warp_features/src/lib.rs` (+ `RELEASE_FLAGS`), Cargo feature `agent_workspace` in `app/Cargo.toml` `default`, mapped in `app/src/features.rs`.
- `app/src/lib.rs` declares `pub mod agent_workspace;` (public so stub APIs are not dead code) and calls `agent_workspace::init(ctx)` next to `CLIAgentSessionsModel`. `init` registers `AgentWorkspaceModel`, `GazeClient`, `AccountStore`, `AgentRegistry`, `RulesSync`, `SubagentSync`, `BrainsModel` unconditionally; behavior is gated by `agent_workspace::is_enabled()`.
- `session`: `PaneWorkspaceSpec::into_binding(default_brains)` and `AgentWorkspaceModel::bind_spec(id, spec, ctx)` replace a `From` impl (defaults need settings). `session::bind_pane_spec(uuid, Option<spec>, ctx)` is what the template hunk calls; it returns the spec's `extra_env` as the `create_session` env. `session::default_binding(ctx)` builds the settings defaults.
- `env`: `build_session_env(session, &binding, &paths, &custom_agents, account_dir_exists) -> SessionEnv` (pure) and `SessionEnv::merge_into(&mut env)`; `apply_session_env(&mut env, uuid, ctx)` is the `create_session` hook and is a no-op when the flag or the models are absent (unit tests of other modules).
- `gaze`: `GazeClient` is `Clone` (shared `Arc` state) and also the registered singleton: `GazeClient::as_ref(ctx).clone().run::<T>(args, ctx)` then `ctx.spawn(future, callback)`. `availability()` reflects the last run. `runner::run_json(RunRequest)` and `types::parse_envelope` are public for direct tests; `types` has the data structs for every command of section 5 (`Brain`, `BrainRename`, `BrainRemoval`, `BrainMerge`, `PendingNote`, `PendingSource`, `PendingAssignment`, `PendingDiscard`, `SetupResult`).
- `brains`: stubs live in `brains/tab_menu.rs` (`BrainsTabAction`, `tab_menu_items`, `handle_tab_action`) and are re-exported from `brains/mod.rs`; `workspace_actions::handle` dispatches `Brains(_)` to `brains::handle_tab_action`.
- `new_tab::open_chooser` already calls `Workspace::toggle_tab_configs_menu` (now `pub(crate)`); `get_new_tab_startup_directory` is now `pub(crate)`.
- Tab menu: `app/src/tab.rs` adds a separate menu section `agent_workspace_menu_items` (after the modify section) that calls `brains::tab_menu_items(session, ctx)` with the focused pane's `SessionId`, obtained from the new `PaneGroup::active_session_uuid(ctx)` (`app/src/pane_group/mod.rs`). D renders both "Account: …" and the Brains section from `tab_menu_items`.
- Settings pages: the five page views live in `app/src/settings_view/agent_workspace/{accounts,agents,brains,rules,subagents}_page.rs`, each with its own `XPageAction` enum (empty in S; `SettingsAction::Workspace*(XPageAction)` dispatches to it) and its own `init_actions_from_parent_view` (B adds the Command Palette toggles there). All five share `AgentWorkspacePageEvent { FocusModal, OpenFile(PathBuf), ShowToast { .. } }` from `settings_view/agent_workspace/mod.rs`, forwarded by `SettingsView::handle_agent_workspace_page_event`, so no page needs to touch `settings_view/mod.rs`. `SettingsPageViewHandle` (`settings_page.rs`) and `settings_view/mod_tests.rs` (`ALL_SECTIONS`) were updated by S. The umbrella "Agent workspace" is inserted after "Agents" only when the flag is on; pages also gate `should_render` on it. `PageDescriptionWidget` is a placeholder each owner replaces.
- `DefaultSessionMode::Chooser` exists; `features_page.rs` (C) still lists it through `DefaultSessionMode::iter()` until C filters it by flag (with the flag off it resolves to Terminal anyway).
- `PaneTemplate.workspace` was added to every struct literal, including `crates/integration/src/test/launch_configs.rs`.

Files each part may touch without conflicts after S:
- **A:** `app/src/agent_workspace/accounts/{mod,fs}.rs` (+ tests), `agents/{mod,detect}.rs` (+ tests), `gaze/setup.rs`, `app/src/settings_view/agent_workspace/{accounts_page,account_name_modal,agents_page,custom_agent_modal}.rs`.
- **B:** `app/src/agent_workspace/rules/**`, `subagents/**`, `app/src/settings_view/agent_workspace/{rules_page,subagents_page}.rs`.
- **C:** `app/src/agent_workspace/new_tab/**`, `app/src/settings_view/features_page.rs`.
- **D:** `app/src/agent_workspace/brains/**`, `gaze/{brain,pending}.rs`, `app/src/settings_view/agent_workspace/{brains_page,brain_merge_modal,brain_name_modal}.rs`, `app/src/app_state.rs`, `crates/persistence/**`, `app/src/persistence/sqlite.rs` (+ `sqlite_tests.rs`), `app/src/pane_group/pane/terminal_pane.rs` (snapshot + close hook), `app/src/pane_group/mod.rs` restore hunk only, `app/src/root_view.rs`, plus mechanical `agent_workspace: None` additions in snapshot test fixtures (`launch_config_tests.rs`, `root_view_tests.rs`, `sqlite_tests.rs`).
- Shared S files (`agent_workspace/{mod,ids,paths,settings,fs_util,workspace_actions}.rs`, `env/`, `session/`, `gaze/{mod,types,runner}.rs`, `settings_view/agent_workspace/mod.rs`, and all wiring files) change only through a follow-up S commit.

### 2. Settings (`app/src/agent_workspace/settings.rs`, group `AgentWorkspaceSettings`)
All `sync_to_cloud: SyncToCloud::Never`, `surface: GUI`, `supported_platforms: DESKTOP`, persisted in `~/.warp-oss/settings.toml`.

| Field / type | toml_path | Default |
|---|---|---|
| `default_account: String` | `agent_workspace.accounts.default` | `""` (global login) |
| `hidden_builtin_agents: Vec<String>` (settings keys) | `agent_workspace.agents.hidden` | `[]` |
| `custom_agents: Vec<CustomAgent>` | `agent_workspace.agents.custom` | `[]` |
| `default_brains: Vec<String>` | `agent_workspace.brains.default` | `[]` (no memory) |
| `gaze_path: String` | `agent_workspace.gaze.path` | `""` (resolve `gaze` in interactive PATH) |
| `rules_targets: Vec<RulesTarget>` | `agent_workspace.rules.targets` | all |
| `rules_include_global: bool` | `agent_workspace.rules.include_global` | `true` |
| `subagent_targets: Vec<SubagentTarget>` | `agent_workspace.subagents.targets` | all |
| `auto_sync: bool` | `agent_workspace.sync.auto` | `true` |
| existing `default_session_mode` | `general.default_session_mode = "chooser"` | unchanged |

```rust
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct CustomAgent {
    pub id: String,                         // slug, unique, generated from name on create
    pub name: String,
    pub command: String,                    // run as typed by the shell
    #[serde(default)] pub detect: Option<String>,             // executable; default first word of command
    #[serde(default)] pub env: BTreeMap<String, String>,
    #[serde(default)] pub account_env: BTreeMap<String, String>, // values may contain {account_dir}
}
#[serde(rename_all = "snake_case")] pub enum RulesTarget { Claude, Codex, OpenCode, Gemini }
#[serde(rename_all = "snake_case")] pub enum SubagentTarget { Claude, Codex, OpenCode, Antigravity }
```
Example (`settings.toml`):
```toml
[agent_workspace.accounts]
default = "acme"
[[agent_workspace.agents.custom]]
id = "globex-bot"
name = "Globex Bot"
command = "globex-bot --tui"
account_env = { GLOBEX_HOME = "{account_dir}/globex" }
```
Per AGENTS.md, toggles (`auto_sync`, `include_global`) get Command Palette enable/disable entries (A adds for none; B adds both in its page module's `init_actions_from_parent_view`).

### 3. New-tab flow (C)
1. `AddDefaultTab` with `Chooser` → `new_tab::open_chooser` → `workspace.toggle_tab_configs_menu(ctx)` (keyboard source, first item selected = Terminal).
2. `new_tab::menu_items(ctx)`: for each `AgentRegistry::launchers()`: if `supports_accounts` and `AccountStore::accounts()` non-empty → one `MenuItemFields::new(format!("{} — {}", name, account))` per account, default account first, plus none when no default; else one item. Action `WorkspaceAction::AgentWorkspace(AgentWorkspaceAction::NewTab(LaunchSpec{..}))`. Icon from `CLIAgent::icon()` (`app/src/terminal/cli_agent.rs:307`, returns `Option<Icon>`) when builtin, generic otherwise. The shortcut label is not attached to these items.
3. `new_tab::handle`: cwd from `get_new_tab_startup_directory(NewSessionSource::Tab, …)` (`app/src/workspace/view/startup_directory.rs:48`, was `pub(super)`; S makes it `pub(crate)`); build
   `PaneTemplateType::PaneTemplate { cwd, commands: vec![CommandTemplate { exec: launcher.command }], is_focused: Some(true), pane_mode: PaneMode::Terminal, shell: None, workspace: Some(PaneWorkspaceSpec { account, agent: Some(id), brains: None /* defaults applied by session model */, extra_env: custom.env }) }`
   and call `add_tab_with_pane_layout(PanesLayout::Template(..), Arc::new(HashMap::new()), Some(title), ctx)`.
4. Template path (S hunk) binds the spec under the new pane's `SessionId`, then `create_session` → `apply_session_env` adds the env. The shell starts with it; `set_pending_command_queue` runs the agent, which inherits the env.
5. Account env per agent, built by `env::build_session_env` (pure):
   - always `GAZE_SESSION_ID`, `GAZE_BRAINS_FILE` (overwrite any caller value). `WARP_SESSION_ID` belongs to Warp (the shell bootstrap scripts overwrite it) and is never set or read by the agent workspace;
   - `agent = Builtin(b)` with `b.account_env() = Some((var, sub))` and an account → `var=<account_dir>/<sub>`;
   - `agent = Custom(c)` with an account → each `account_env` entry with `{account_dir}` substituted;
   - `agent = None` (Terminal, splits, restored panes without binding) with an account (explicit or default) → both `CLAUDE_CONFIG_DIR` and `CODEX_HOME`;
   - account vars use `entry().or_insert` so caller-supplied env wins; `extra_env` is inserted the same way.
   - unknown account (deleted folder) → account vars omitted, `log::warn!` without values.
6. Splits and other new panes have no pre-binding → `binding_or_default` (default account, default brains).

### 4. Brains session file lifecycle (D)
Format (contract): `{"version":1,"brains":["acme","globex"],"updated_at":"2026-12-22T20:00:00Z"}`. Dir `brain_sessions/` 0700, files 0600.
- **Writer:** `SessionFileWriter` owns one background thread fed by a channel; requests `Write(SessionId, Vec<BrainName>)` / `Delete(SessionId)` are applied in order (latest wins, no out-of-order renames). Write = `fs_util::write_atomic` (tmp `<uuid>.json.tmp-<pid>` in the same dir, `fsync`, `rename`). Warp is the only writer.
- **Create:** `apply_session_env` (S) calls `AgentWorkspaceModel::binding_or_default`; S emits `AgentWorkspaceEvent::Bound`. D subscribes: enqueue `Write`. Every pane gets a file; it is written with `[]` (or the defaults) at bind time. A missing file means no brains, so pane spawn never waits for the write.
- **Update:** `BrainsTabAction::Toggle` → new list (append on load, remove on unload; unloading the last explicit brain yields `[]`) → `set_brains` → `BrainsChanged` → `Write`. `UnloadAll` → `[]` → `Write`.
- **Close pane:** hook in `TerminalPane::detach` on `DetachType::Closed` (`app/src/pane_group/pane/terminal_pane.rs:414`). Undo-close does not create a new pane: closing first detaches with `DetachType::HiddenForClose` (`pane_group/mod.rs:4864`, `:7821`) and keeps the same `TerminalPane` (same uuid, PTY alive); `DetachType::Closed` only fires when the grace period expires (`cleanup_closed_pane`, `pane_group/mod.rs:5608`) or the tab is closed (`clean_up_panes`, `:7799`). So: on `Closed` enqueue `Delete` and `unbind`; do nothing on `HiddenForClose`/`Moved`.
- **Quit:** files are kept (persistent sessions keep agents running and reading them).
- **Startup GC:** after restore (next to `prune_persistent_sessions` in `root_view.rs`), delete `brain_sessions/*.json` whose uuid is not a restored terminal pane, and stale `*.tmp-*`. Never runs without a restored snapshot (same guard as GH9416).
- **Gaze-side changes:** after a successful `brain rename/rm/merge`, D rewrites every binding containing the brain (rename → replace; rm → remove; merge → replace with target, dedupe, keep order).
- **Persistence:** `TerminalPaneSnapshot.agent_workspace: Option<String>` with JSON `PaneWorkspaceSnapshot { version: 1, account, agent, brains }` (`agent` serialized as `"claude"` / `"custom:<id>"`). Migration `crates/persistence/migrations/YYYY-MM-DD-HHMMSS_add_agent_workspace_to_terminal_panes/` (naming as `2025-08-20-113907_add_llm_model_override_to_terminal_panes`): `up.sql` `ALTER TABLE terminal_panes ADD COLUMN agent_workspace TEXT;`, `down.sql` `ALTER TABLE terminal_panes DROP COLUMN agent_workspace;`. `schema.rs` gains `agent_workspace -> Nullable<Text>`.
- **Snapshot:** `TerminalPane::snapshot` (`app/src/pane_group/pane/terminal_pane.rs:482`) fills the column from `AgentWorkspaceModel::binding`.
- **Restore** (`pane_group/mod.rs:1697`): before `create_session`, parse the column and `bind`. If the brains file exists and parses with `version == 1`, its list wins over the snapshot (covers a crash between write and snapshot); if it is missing but the snapshot has a non-empty list, rewrite it. Invalid JSON in either → `[]` (no brains), `log::warn!`.

### 5. gaze CLI contract (implemented in gaze in parallel; Warp consumes it)
All commands accept `--json`; with `--json` stdout is exactly one JSON envelope, also on error. Exit codes: `0` ok, `1` handled error (envelope with `ok:false`), `2` usage error (envelope if parseable flags included `--json`). Timestamps RFC 3339 UTC. Names follow `^[a-z0-9][a-z0-9._-]{0,63}$`.

Envelope:
```json
{"ok":true,"command":"brain ls","schemaVersion":1,"generatedAt":"2026-12-22T20:00:00Z","meta":{},"data":{}}
{"ok":false,"command":"brain rm","schemaVersion":1,"generatedAt":"2026-12-22T20:00:00Z",
 "error":{"code":"not_empty","message":"brain 'acme' has 128 notes; use --force"}}
```
Error codes: `not_found`, `already_exists`, `invalid_name`, `not_empty`, `conflict`, `unsupported_agent`, `io`, `internal`. Warp rejects `schemaVersion != 1` as `GazeAvailability::Incompatible`.

`gaze brain ls --json`
```json
{"ok":true,"command":"brain ls","schemaVersion":1,"generatedAt":"…",
 "meta":{"count":2},
 "data":[
  {"name":"acme","title":"Acme","notes":128,"rules":6,"pending":0,"createdAt":"2026-01-10T09:00:00Z","updatedAt":"2026-12-20T18:30:00Z"},
  {"name":"globex","title":"Globex","notes":12,"rules":0,"pending":0,"createdAt":"2026-11-02T12:00:00Z","updatedAt":"2026-11-02T12:00:00Z"}]}
```
`title` may equal `name`. `pending` counts pending notes whose `suggestedBrains` include this brain. Groups no longer exist.

`gaze brain create <name> [--title <t>] --json` → `data`: one brain object. `already_exists`, `invalid_name`.
`gaze brain rename <old> <new> --json` → `data`: `{"from":"acme","brain":{…}}`. `not_found`, `already_exists`.
`gaze brain rm <name> [--force] --json` → `data`: `{"name":"acme","removedNotes":0,"removedRules":0}`. `not_empty` without `--force`.
`gaze brain merge <from> <into> --json` → `data`: `{"from":"globex","into":"acme","movedNotes":12,"movedRules":0,"brain":{…into…}}`. `from` is deleted.

`gaze pending ls --json [--session <uuid>] [--limit N]`
```json
{"ok":true,"command":"pending ls","schemaVersion":1,"generatedAt":"…","meta":{"count":1,"total":1},
 "data":[
  {"id":"p_7k2m9x","kind":"decision","title":"Use tmp+rename for session files",
   "snippet":"Warp writes the brains file atomically…","createdAt":"2026-12-22T19:55:00Z",
   "source":{"agent":"claude","sessionId":"3f0c1e2a-5b6d-4e7f-8a9b-0c1d2e3f4a5b","cwd":"/Users/demo/dev/acme"},
   "suggestedBrains":["acme","globex"]}]}
```
`kind` ∈ gaze note kinds (`fact`, `decision`, `rule`, `correction`, `convention`, …; Warp shows unknown kinds verbatim). `source.*` may be `null`; `suggestedBrains` may be empty. `sessionId` is the `GAZE_SESSION_ID` that captured it.
`gaze pending assign <id> <brain> --json` → `data`: `{"id":"p_7k2m9x","brain":"acme","noteId":"n_demo0001"}`.
`gaze pending discard <id> --json` → `data`: `{"id":"p_7k2m9x"}`.
`gaze setup --agent claude|codex|opencode --config-dir <dir> --json` → `data`: `{"agent":"claude","configDir":"/Users/demo/.warp-oss/accounts/acme/claude","changed":["settings.json"],"alreadyConfigured":false}`. `unsupported_agent`.

Expected gaze behavior for the session file (gaze side, stated so both sides agree): read `GAZE_BRAINS_FILE` on each hook and MCP call (no caching beyond mtime); the ONLY source of brains is `GAZE_BRAINS_FILE` (or `GAZE_BRAINS=a,b` outside Warp); no cwd/git/bita resolution, no global brain, no groups. Missing/unreadable file, `version != 1` or `[]` → no brains: search returns a 'no brain loaded in this session' message, hooks inject nothing (session-start may inject one line saying no brain is loaded), writes are rejected, harvest does not run. Present → exactly those brains for search and rule injection. Writes (`gaze_remember`, `gaze_rule_add`): 1 loaded → that brain; >1 → require explicit `brain` among the loaded ones, otherwise error telling the agent to ask the user; a `brain` not loaded → error. Harvest: 1 loaded → write there; >1 → pending with `suggestedBrains` = loaded list and `source.sessionId`. The UserPromptSubmit hook detects changes in the file (per `GAZE_SESSION_ID`) and injects 'loaded X / unloaded Y' plus the newly loaded brains' rules. Unknown names are ignored with a warning on stderr.

Warp side (`gaze/runner.rs`, S):
```rust
pub enum GazeAvailability { Unknown, Available { path: PathBuf }, Missing, Incompatible { schema_version: u32 } }
pub enum GazeError { Missing, Timeout, Spawn(String), Exit { code: i32, stderr_tail: String }, Api { code: String, message: String }, Parse(String), Incompatible(u32) }
impl GazeClient { pub fn run<T: DeserializeOwned + Send + 'static>(&self, args: Vec<String>, ctx: &mut AppContext) -> BoxFuture<'static, Result<T, GazeError>>; }
```
- Binary: `gaze_path` if set, else `resolve_executable_in_path("gaze", interactive PATH)`; cached; re-resolved once after `Missing`/`Spawn` errors and when the setting changes.
- Idiom: `GazeClient::run` returns a `BoxFuture` built on `command::r#async::Command` (non-blocking process I/O, `kill_on_drop(true)`) raced against `warpui::r#async::Timer::after` with `futures::future::select` (pattern `app/src/tui_onboarding_markers.rs:364`); callers hand it to `ctx.spawn(future, callback)` (`ModelContext::spawn`, `crates/warpui_core/src/core/model/context.rs:395`). It is `--json` appended, stdin null, env = process env + interactive PATH, 10 s timeout (kill on timeout), stdout capped at 8 MiB, stderr tail 4 KiB (never logged at info; `log::debug!` only).
- Results return to the model via the spawn callback; the UI never blocks. `BrainsModel` caches `brain ls` (refresh on Brains page open, tab menu open if older than 30 s, after mutations) so the tab menu renders from cache instantly and refreshes in place.
- Missing gaze: availability `Missing`; tab menu shows a disabled "Brains (gaze not installed)"; account creation marks `SetupStatus::GazeMissing`; env injection is unaffected.

### 6. Rules renderer and sync (B)
Line-based renderer for per-agent blocks; the rules below are the contract and its tests use fictional data.
```rust
// rules/render.rs
#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub enum RenderAgent { Claude, Codex, OpenCode, Cursor, Gemini }
impl RenderAgent { pub fn names(self) -> &'static [&'static str]; } // Gemini: ["gemini","antigravity","agy"]
pub fn render_for_agent(source: &str, agent: RenderAgent) -> String;

// rules/managed_block.rs
pub struct BlockMarkers { pub begin: &'static str, pub end: &'static str }
pub const WARP_RULES_MARKERS: BlockMarkers = BlockMarkers { begin: "<!-- warp:rules:begin -->", end: "<!-- warp:rules:end -->" };
pub const LEGACY_MARKERS: &[BlockMarkers] = &[BlockMarkers { begin: "<!-- kit:nursery:begin -->", end: "<!-- kit:nursery:end -->" }];
pub enum ManagedBlockWarning { LegacyBlockRemoved { marker: &'static str } }
pub enum ManagedBlockError { MissingEnd { marker: &'static str }, MarkerInContent { marker: &'static str } }
pub struct ManagedBlockOutcome { pub content: String, pub changed: bool, pub warnings: Vec<ManagedBlockWarning> }
pub fn apply_managed_block(existing: Option<&str>, rendered: &str) -> Result<ManagedBlockOutcome, ManagedBlockError>;
```
Rendering rules (line-based):
- Opener `^:::\s*agent\s+(.+?)\s*$`, closer `^:::\s*$`. Targets split on whitespace or commas, case-insensitive; `!name` negates.
- Only positives → include iff the agent matches one; only negatives → include unless negated; mixed → negated wins, else include iff positive matches.
- No nesting: an opener inside an open block is literal text of that block. Unclosed block runs to EOF. Stray closer outside a block is kept as text. Marker lines are never emitted.
- After rendering, collapse `\n{3,}` to `\n\n`; trailing newline normalized to one. Rendering happens before any frontmatter parsing (subagents too). Antigravity is rendered as `Gemini` for memory files. CRLF input is accepted.
Managed block:
- The legacy managed block (`<!-- kit:nursery:begin/end -->`, written by an older tool) is replaced. Markers only count as whole lines (compared after trimming); a marker inside other text is plain text.
- Refused without writing (`TargetOutcome::Failed`, shown in the Rules page): a begin marker (warp or legacy) with no end marker after it (`MissingEnd`), and rendered rules containing any marker string (`MarkerInContent`). `RULES_TEMPLATE` contains no marker.
- Remove legacy blocks first. If the warp begin/end exist → replace between them (markers kept). No marker → insert at the position of a removed legacy block if any, else append with one blank line separator. Content outside is byte-identical. When the file contains `\r\n`, the block and its separators use `\r\n`.
- `changed == false` → no write and no backup. Otherwise the previous content goes to `<file>.backup` when that file is absent or identical; an existing `.backup` with different content is never overwritten: the previous content goes to `<file>.backup-<YYYYMMDDTHHMMSS.mmm>` and only the newest 5 of those are kept. Then `write_atomic`, preserving the file's mode.
- Account destinations (`RulesDestination.account_dir`) refuse (`Failed`) a symlinked `claude/`/`codex/`/`agents/` folder or destination file and any canonical path outside the account folder (`fs_util::ensure_within_account`). Global destinations follow symlinks (dotfiles) and write the real file once.
- `write_atomic` creates a sibling `<name>.tmp-<random hex>` with `create_new`, `O_NOFOLLOW` and the final mode (0600 for sensitive files), syncs it and renames it over the destination.
- The source is never created by a sync: a missing `RULES.md` → status `SourceMissing`, nothing written; the page offers "Create RULES.md" (the only path that writes `RULES_TEMPLATE`). Whether the source exists is cached in `RulesSync` (refreshed at start, after each sync, on watcher events and after creating it), never probed per render.
Targets (`rules/targets.rs`): per account → `(Claude, <acct>/claude/CLAUDE.md)`, `(Codex, <acct>/codex/AGENTS.md)`; global (if `rules_include_global`) → `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.config/opencode/AGENTS.md`, `~/.gemini/GEMINI.md`; filtered by `rules_targets`. Cursor has no user-level destination in v1.
Subagents: with no source file (missing or empty `agents/`) the sync does nothing: no writes, no removals, no plugin. `Manifest::write_owned` reports `Unmanaged` when the file's hash differs from the one recorded (edited by the user); `remove_stale` deletes only absolute paths directly inside a known destination folder (any target, enabled or not) and forgets other entries (`OutsideDestinations`); the manifest is 0600. Antigravity install is `Skipped("agy is not on PATH")` (logged with the reason) instead of failing.
Account import (`accounts::fs`): requires real markers (`.credentials.json`, `.claude.json`, or `settings.json` with `projects/` for Claude; `auth.json` for Codex; an account folder needs a `claude/` or `codex/` subfolder with those markers), rejects symlinks (`symlink_metadata`), folders containing `.git`, the home folder and its ancestors, and anything overlapping the Warp root or accounts folder (compared via the canonicalized existing prefix). It moves with `rename`, falling back to copy + byte-for-byte verification + removal across devices, and runs on a background task; the outcome arrives as `AccountStoreEvent::ImportFinished`.
`RulesSync` (singleton): `sync_now(ctx)` runs on the background executor, returns `Vec<TargetResult { path, agent, outcome: Written | Unchanged | Failed(String), warnings }>`, stored in memory and in `sync_state_dir()/rules_last.json`. Triggers: startup, `AccountStoreEvent::AccountsChanged`, source file change (debounced 500 ms; use `watcher::BulkFilesystemWatcher` (`crates/watcher/src/lib.rs:149`) as `app/src/warp_managed_paths_watcher.rs` and `app/src/ai/skills/file_watchers/skill_watcher.rs` do), "Sync now". `auto_sync == false` disables all but "Sync now".

Subagents (`subagents/`): source `agents/*.md` → `render_for_agent` per target → parse YAML frontmatter (`name` default file stem, `description` required, `tools` list, `model`, `effort`; the field set is the contract) → body.
- Claude: `<dir>/agents/<name>.md`, frontmatter `name, description, tools (comma list), model` + body.
- Codex: `<CODEX_HOME>/agents/<name>.toml`: `name`, `description`, `developer_instructions = '''…'''` (body; if it contains `'''` fall back to a basic multi-line string with escaping), `model_reasoning_effort` (`max`→`xhigh`), `[features] shell_tool = false` when `tools` lacks `Bash`.
- OpenCode: `~/.config/opencode/agents/<name>.md`: `description`, `mode: subagent`, `steps` (if present), `permission` with `deny` for each of edit/bash/webfetch/websearch not granted by `tools`.
- Antigravity: generate `antigravity_plugin_dir()` with `plugin.json` and `agents/<name>.md`, tools mapped Read→view_file+list_dir, Grep→grep_search, Glob→find_by_name, Bash→run_command, Edit→replace_file_content, Write→write_to_file, WebFetch→read_url_content, WebSearch→search_web; then run `agy plugin install <dir>` (async, resolved like gaze; skipped with a result `Failed("agy not found")`).
- Destinations: every account (claude, codex) plus global dirs (`~/.claude/agents`, `~/.codex/agents`, opencode, antigravity), filtered by `subagent_targets`.
- Ownership: `sync_state_dir()/subagents_manifest.json` lists files Warp wrote with their content hash. A file is overwritten only if absent, listed in the manifest, or byte-identical to what Warp would write; otherwise reported `Failed("exists and not managed by Warp")`. Files in the manifest whose subagent disappeared are deleted if unchanged since Warp wrote them.

### 7. Security
- Account dirs and `brain_sessions/` are created 0700 (`ensure_private_dir`), session files 0600. Names are validated before any path join (no separators, no `..`).
- Logs never include env values, file contents, note text or gaze stdout; paths are logged home-relative.
- Delete account = move to `.trash`, never `remove_dir_all` on credentials from the UI.
- Custom agent commands are user-authored and executed in the user's shell exactly like a typed command; no extra privileges.
- No secrets in examples, tests or fixtures (Acme/Globex/example.com only); the repo is public.

## Testing and validation
Unit tests in sibling `*_tests.rs` files, wired with `#[cfg(test)] #[path = "…_tests.rs"] mod tests;`.

| Area (owner) | Tests |
|---|---|
| ids (S) | `account_name_rejects_separators_dots_and_trash`, `session_id_formats_hyphenated_lowercase`, `session_id_from_pane_uuid_bytes` |
| env (S) | `every_pane_gets_session_id_and_brains_file`, `claude_account_sets_claude_config_dir_only`, `codex_account_sets_codex_home_only`, `terminal_with_default_account_sets_both`, `global_login_agents_get_no_account_env`, `custom_agent_account_env_substitutes_account_dir`, `caller_env_wins_for_account_vars`, `session_vars_always_overwrite`, `missing_account_dir_omits_account_vars` |
| session (S) | `bind_then_binding_or_default_returns_bound`, `defaults_come_from_settings`, `set_brains_emits_event`, `counts_sessions_by_account_and_brain` |
| fs_util (S) | `write_atomic_replaces_and_leaves_no_tmp`, `write_atomic_sets_mode`, `ensure_private_dir_tightens_mode` |
| gaze types/runner (S) | fixtures for every envelope above parse; `error_envelope_maps_to_api_error`; `schema_version_2_is_incompatible`; `timeout_kills_process` (fake script); `missing_binary_reports_missing` |
| accounts (A) | `create_makes_private_claude_and_codex_dirs`, `duplicate_name_is_rejected`, `rename_refused_while_bound`, `delete_moves_to_trash_with_timestamp`, `reload_lists_only_valid_dirs` |
| agents (A) | `detects_builtins_in_given_path`, `hidden_builtins_are_not_launchers`, `custom_detect_defaults_to_first_word`, `launcher_order_is_builtin_then_custom` |
| render (B) | `positive_targets_include_only_listed`, `negated_only_excludes_listed`, `mixed_negation_wins`, `comma_and_space_separated_targets`, `case_insensitive_names`, `unclosed_block_runs_to_eof`, `stray_closer_is_text`, `nested_opener_is_literal`, `collapses_three_or_more_newlines`, `antigravity_renders_as_gemini`, `frontmatter_inside_block_is_rendered_first` |
| managed_block (B) | `replaces_between_markers_preserving_outside`, `missing_end_replaces_to_eof_with_warning`, `no_marker_appends`, `legacy_block_is_removed_and_replaced_in_place`, `unchanged_content_reports_not_changed`, `empty_file_gets_block` |
| subagents (B) | `claude_frontmatter_shape`, `codex_toml_effort_max_maps_to_xhigh`, `codex_disables_shell_without_bash`, `codex_body_with_triple_quotes_is_escaped`, `opencode_denies_ungranted_tools`, `antigravity_maps_tools`, `unmanaged_file_is_not_overwritten`, `removed_subagent_file_is_deleted_if_unchanged` |
| new_tab (C) | `menu_lists_terminal_then_agents_then_custom`, `account_capable_agent_listed_per_account_default_first`, `launch_spec_builds_template_with_workspace_and_command`, `chooser_is_terminal_when_flag_off` |
| brains (D) | `writer_applies_requests_in_order`, `toggle_appends_and_removes`, `unloading_last_brain_writes_empty_list`, `unload_all_writes_empty_list`, `gc_removes_unrestored_and_tmp_files`, `restore_prefers_valid_file_over_snapshot`, `rename_merge_rm_rewrite_bindings`, `snapshot_json_round_trip`; persistence round trip in `app/src/persistence/sqlite_tests.rs` as done for `llm_model_override` (there is no per-migration test) |

Integration (GUI, `crates/integration`, optional in v1): open the chooser with `Chooser` default and a fake `claude` script on PATH that prints `CLAUDE_CONFIG_DIR` and `GAZE_SESSION_ID`; assert the block output.

Validation order per AGENTS.md: targeted `cargo nextest run -p warp <module filter>`, then `cargo clippy -p warp --all-targets --tests -- -D warnings` (package of `app/` is `warp`), then `./script/format`.

### Manual verification
1. With AI off, Settings > Features > Default mode = "Ask (chooser)"; Cmd+T opens the menu on Terminal; Enter opens a terminal; `echo $GAZE_SESSION_ID $GAZE_BRAINS_FILE` prints both. (Behavior 10, 11)
2. Add accounts `acme` and `globex`; the menu shows "Claude Code — acme" and "— globex"; open one; `echo $CLAUDE_CONFIG_DIR` in a split of that pane shows the default account (splits do not inherit). (2, 8, 11)
3. Load `acme` from the tab menu; `cat $GAZE_BRAINS_FILE` shows `["acme"]`; load `globex`, unload `acme`, choose "Unload all" (file shows `[]`, agent says no brain is loaded). (14–16)
4. Quit and relaunch (with and without persistent sessions): same `GAZE_SESSION_ID`, same brains. Close the pane: the file is deleted when the pane is permanently closed (`DetachType::Closed`); with undo-close enabled that happens after the undo grace period, not when the pane disappears. A brains file Warp cannot read (malformed or a newer version) is neither rewritten nor deleted: the pane starts without brains, its tab shows "brains file unreadable", and picking brains for the pane rewrites the file. Brain changes for a closed pane are ignored. `PaneWorkspaceSnapshot` also stores `extra_env` as entered (the custom agent form warns not to put secrets there). (12)
5. Rename `globex` to `globex2` on the Brains page: open tabs' files update. (17)
6. Remove gaze from PATH and relaunch: Brains page shows "gaze not found"; tabs still get env vars. (19)
7. Edit `RULES.md` with a `::: agent codex` block: after auto sync, only `AGENTS.md` files contain it; text outside the managed block in `~/.claude/CLAUDE.md` is unchanged; a `.backup` exists; an old legacy managed block is gone. (21–23)
8. Add `agents/reviewer.md` with tools `Read, Grep`: Claude md, Codex toml with `shell_tool = false`, OpenCode md with bash/edit denied, and the Antigravity plugin are produced; deleting the source removes them. (24)

## Delegation plan
| Step | Agent | What | Depends on | Touches |
|---|---|---|---|---|
| 0 | researcher | Done in S: repo-side **verify** items resolved inline; renderer contract items (frontmatter fields, test cases, CRLF) remain for B | — | read-only |
| 1 | developer (S) | Skeleton commit: shared-file wiring, S-owned modules complete with tests, stubs | 0 | files in the S table |
| 2a | developer (A) | Accounts + agents + Accounts/Agents pages + `gaze setup` | 1 | A files |
| 2b | developer (B) | Rules + subagents + Rules/Subagents pages | 1 | B files |
| 2c | developer (C) | Chooser menu, launch, Features dropdown | 1 | C files |
| 2d | developer (D) | Brains model, session file, persistence, tab menu, Brains page, gaze brain/pending | 1 | D files |
| 2e | developer (gaze repo) | Implement the section 5 contract in gaze | — (contract fixed here) | gaze repo |
| 3 | qa-automation | Run unit tests per part, integration test, manual checklist | 2a–2e | — |
| 4 | security | Review fs permissions, trash flow, logging of env/paths | 2a, 2d | A, D files |
| 5 | code-reviewer | Review merged branch before the MR to `develop` | 3, 4 | — |
| 6 | documenter | Copy spec to `specs/agent-workspace/`, README/settings docs | 5 | specs/ |

2a–2d run in parallel worktrees (`isolation: "worktree"`) on sub-branches of `feature/agent-workspace`; merge order A, B, C, D (no shared files, so order only matters for runtime integration).

## Risks and mitigations
1. **Upstream merge conflicts** in `settings_view/mod.rs`, `workspace/view.rs`, `pane_group/mod.rs`: kept to one-line hooks behind the flag; logic lives in `agent_workspace/`.
2. **Agent reads brains file mid-write:** atomic rename; gaze tolerates a missing file.
3. **Persistent sessions keep agents alive after quit:** files are never deleted on quit; GC only after restore.
4. **Overwriting user files:** managed block + backup for rules; manifest ownership for subagents.
5. **Slow or hanging gaze:** background execution, 10 s timeout, cached list for the tab menu.
6. **Exhaustive matches on `DefaultSessionMode::Chooser`** in upstream code: done once in S; compiler-enforced.

## Follow-ups
- Split panes inheriting account and brains.
- Per-account login for opencode/Cursor/Antigravity if those CLIs gain a config-dir variable.
- Footer chip for brains in the CLI agent footer (currently AI-gated, **verify** with AI off).
- Cursor user-level rules destination.
