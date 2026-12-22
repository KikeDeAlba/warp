# Product Spec: Agent workspace (accounts, new-tab chooser, brains, rules and subagents)
GitHub issue: none (fork feature)
Figma: none provided

## Summary
Warp manages the coding-agent CLIs it hosts: each tab runs with a chosen account (claude, codex), a new tab can be opened as Terminal, a detected agent or a custom agent, each tab carries its own set of gaze brains that can be loaded and unloaded while the agent runs, and one set of general rules and subagents is rendered into every agent CLI's native format. Everything is configured from new settings pages and works with Warp AI turned off.

## Problem
Users who run several agent CLIs with several accounts (for example a personal and an Acme account for Claude) juggle `CLAUDE_CONFIG_DIR`/`CODEX_HOME` by hand, keep rules and subagent definitions in sync across four CLIs with external scripts, and cannot tell an agent which project memory (gaze brain) to use per tab without restarting it.

## Goals
- Pick the agent and the account when opening a tab, with the keyboard, in one step.
- Every tab gets a stable session id and a brains file; claude and codex tabs also get their account directory.
- Load or unload brains in a running tab; the agent sees the change on its next gaze call, without restarting.
- One source for rules (`RULES.md`) and one folder of subagents, rendered and written to each CLI.
- All of it is available with Warp AI disabled and behind one feature flag.

## Non-goals
- Changing the account of a running process (environment is fixed at spawn; the user opens a new tab).
- Per-account login for opencode, Cursor (`agent`), Antigravity (`agy`) or Gemini: they use their global login.
- Project-level rules files (`./CLAUDE.md` in a repo); only user-level destinations are managed.
- Editing `RULES.md` or subagents inside Settings (they open in the configured editor).
- Implementing gaze itself; Warp consumes the gaze CLI contract defined in the tech spec.
- Adding CLI agents to `SessionConfigModal` / tab-config session types.

## Behavior

### Accounts
1. Settings > Agent workspace > Accounts lists the folders in `~/.warp-oss/accounts/`. Each account shows whether its `claude/` and `codex/` directories exist and how many open tabs use it.
2. "Add account" asks for a name (lowercase letters, digits, `.`, `_`, `-`; 1–64 chars; unique). Warp creates `accounts/<name>/claude` and `accounts/<name>/codex` with owner-only permissions and, if gaze is installed, runs `gaze setup` for claude and codex against those directories. A failed setup is shown on the account row with a "Retry setup" button; the account is still created.
3. "Log in" on an account row opens a new tab running `claude` (or `codex login`) with that account.
4. Rename and Delete are disabled while an open tab uses the account. Delete asks for confirmation and moves the folder to `~/.warp-oss/accounts/.trash/<name>-<timestamp>/` (credentials are never silently destroyed).
5. "Default account" (dropdown, includes "None (global login)") is used for Terminal tabs and for agent tabs opened without an explicit account.

### Agents and the new-tab chooser
6. Settings > Agent workspace > Agents lists the built-in agents (Claude Code `claude`, Codex `codex`, OpenCode `opencode`, Cursor `agent`, Antigravity `agy`, Gemini `gemini`) with the resolved executable path or "Not found", resolved against the user's interactive shell PATH. Each has a "Show in new-tab menu" toggle. "Re-detect" refreshes.
7. Custom agents: add, edit, delete. Fields: name, command line, optional executable to detect (defaults to the first word of the command), optional static environment, optional per-account environment whose values may use `{account_dir}` (e.g. `FOO_HOME={account_dir}/foo`). A custom agent with a per-account environment offers accounts like claude and codex.
8. The new-session menu (the `+` button chevron and the new-tab shortcut when the default mode is Chooser) lists, in order: Terminal, then each detected and enabled built-in agent, then each custom agent whose executable is found, then the existing tab configs and entries. An agent that supports accounts appears once per account, labeled "Claude Code — acme", with the default account first; with no accounts it appears once.
9. Selecting an entry opens a new tab titled with the agent name (and account), in the same startup directory a Terminal tab would use, and runs the agent command after the shell is ready. Quitting the agent leaves the shell open.
10. Settings > Features > "Default mode for new sessions" gains "Ask (chooser)". With it, the new-tab shortcut opens the menu with the first item selected; Enter opens a Terminal. This dropdown is usable with AI disabled (agent and cloud-agent modes stay hidden when AI is off).

### Per-tab environment
11. Every terminal pane (Terminal or agent) starts with `GAZE_SESSION_ID=<uuid>` and `GAZE_BRAINS_FILE=~/.warp-oss/brain_sessions/<uuid>.json`. With an account: claude gets `CLAUDE_CONFIG_DIR=<account>/claude`, codex `CODEX_HOME=<account>/codex`, custom agents their declared mapping. Terminal tabs with a default account get both claude and codex variables so that typing `claude` uses that account.
12. The session id survives quitting and restoring Warp for the same pane, including with persistent sessions.
13. The tab context menu shows "Account: acme" (or "Account: global") as information.

### Brains per tab
14. The tab context menu has a "Brains" section listing gaze brains with a check mark on those loaded in the tab's focused pane. Selecting one toggles it. "Unload all" empties the list. There is no automatic or directory-based resolution and no global brain: a pane with no loaded brains has no memory. "Manage brains…" opens the Brains page.
15. Loading or unloading takes effect on the agent's next gaze call; nothing is restarted.
16. There is no primary brain. With one brain loaded, gaze writes there. With several loaded, the agent must ask the user which brain to write to and pass it explicitly (`brain` argument); gaze rejects writes without it. Session-end harvest with several loaded stores notes as pending (with `suggestedBrains` = loaded list) for review in the Brains page.
17. Settings > Agent workspace > Brains lists brains (name, notes, rules, pending, tabs using it) with Create, Rename, Merge into…, and Delete (confirmation; refuses non-empty brains unless "Delete with notes" is confirmed). Renames, merges and deletes are reflected in every open tab's selection.
18. The same page lists pending notes (captured with no brain) with "Assign to…" and "Discard".
19. If gaze is not installed, the Brains page shows "gaze not found" with a path field; the tab menu shows "Brains (gaze not installed)" disabled. Tabs still get their environment variables.
20. "Default brains for new tabs" (multi-select, default empty = no memory) seeds new panes.

### Rules and subagents
21. Settings > Agent workspace > Rules shows the source `~/.warp-oss/rules/RULES.md` ("Edit"; when missing nothing is synced and the page offers "Create RULES.md", which writes a short template), the destinations with their last result, a toggle per destination, "Sync now" and a per-agent preview.
22. Destinations: for every account, `<account>/claude/CLAUDE.md` and `<account>/codex/AGENTS.md`; and, when "Also write global files" is on (default), `~/.claude/CLAUDE.md`, `~/.codex/AGENTS.md`, `~/.config/opencode/AGENTS.md`, `~/.gemini/GEMINI.md`.
23. Blocks `::: agent claude codex` … `:::` in the source are included only for the listed agents (`!name` excludes). Warp writes only between `<!-- warp:rules:begin -->` and `<!-- warp:rules:end -->` and keeps everything else in the file; a legacy managed block (`<!-- kit:nursery:begin -->`…`<!-- kit:nursery:end -->`) is replaced. Markers count only as whole lines; a file with an unterminated block, or a RULES.md that contains a marker, is not touched and the Rules page shows why. The previous content is kept as `<file>.backup` (an existing different backup is never overwritten; timestamped backups are used instead, newest five kept). CRLF files get a CRLF block.
24. Settings > Agent workspace > Subagents lists `~/.warp-oss/agents/*.md` with parse errors, per-agent results and "Sync now". Subagents are written to each account and global location in each CLI's format (Claude markdown, Codex TOML, OpenCode markdown, Antigravity plugin installed with `agy plugin install`). Files Warp wrote earlier for a subagent that no longer exists are removed; files Warp did not write are never touched.
25. With "Sync automatically" on (default), rules and subagents re-sync when their sources change, when an account is added, and at startup.

## Open questions
- Should a split pane inherit the account and brains of the pane it was split from? (This spec: no; the new pane gets the defaults.)
- Should Terminal tabs with a default account also get account variables for custom agents?
