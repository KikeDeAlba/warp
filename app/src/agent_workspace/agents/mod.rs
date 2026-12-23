use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use settings::Setting as _;
use warp_errors::report_if_error;
use warpui::{AppContext, Entity, ModelContext, SingletonEntity};

use super::ids::{AgentId, BuiltinAgent};
use super::settings::{AgentWorkspaceSettings, CustomAgent};

pub mod detect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launcher {
    pub id: AgentId,
    pub display_name: String,
    pub command: String,
    pub supports_accounts: bool,
    pub executable: Option<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DetectionState {
    Pending,
    Found(PathBuf),
    NotFound,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgentRegistryEvent {
    Changed,
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CustomAgentError {
    #[error("name is required")]
    MissingName,
    #[error("command is required")]
    MissingCommand,
    #[error("invalid environment entry {0:?}: use KEY=VALUE")]
    InvalidEnvEntry(String),
    #[error("invalid environment variable name {0:?}")]
    InvalidEnvKey(String),
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("invalid extra arguments: {0}")]
pub struct InvalidExtraArgs(pub String);

#[derive(Default)]
pub struct AgentRegistry {
    detection: HashMap<BuiltinAgent, DetectionState>,
    custom_detection: HashMap<String, Option<PathBuf>>,
    generation: u64,
    started: bool,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn launchers(&self, ctx: &AppContext) -> Vec<Launcher> {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return Vec::new();
        }
        let settings = AgentWorkspaceSettings::as_ref(ctx);
        build_launchers(
            &self.detection,
            &self.custom_detection,
            settings.hidden_builtin_agents.value(),
            settings.custom_agents.value(),
        )
    }

    pub fn launcher_for(&self, agent: &AgentId, ctx: &AppContext) -> Option<Launcher> {
        build_launchers(
            &self.detection,
            &self.custom_detection,
            &[],
            &custom_agents(ctx),
        )
        .into_iter()
        .find(|launcher| &launcher.id == agent)
    }

    pub fn detection(&self) -> &HashMap<BuiltinAgent, DetectionState> {
        &self.detection
    }

    pub fn custom_detection(&self) -> &HashMap<String, Option<PathBuf>> {
        &self.custom_detection
    }

    pub fn is_detecting(&self) -> bool {
        self.detection
            .values()
            .any(|state| matches!(state, DetectionState::Pending))
    }

    pub fn ensure_detected(&mut self, ctx: &mut ModelContext<Self>) {
        if !self.started {
            self.redetect(ctx);
        }
    }

    pub fn redetect(&mut self, ctx: &mut ModelContext<Self>) {
        self.started = true;
        self.generation += 1;
        let generation = self.generation;
        for agent in BuiltinAgent::all() {
            self.detection.insert(agent, DetectionState::Pending);
        }
        publish_detected(&self.detection);
        ctx.emit(AgentRegistryEvent::Changed);
        let custom_agents = custom_agents(ctx);
        let future = detect::detect_in_user_shell(custom_agents, ctx);
        ctx.spawn(future, move |registry, result, ctx| {
            if registry.generation != generation {
                return;
            }
            registry.apply_detection(result, ctx);
        });
    }

    pub fn apply_detection(
        &mut self,
        result: detect::DetectionResult,
        ctx: &mut ModelContext<Self>,
    ) {
        self.generation += 1;
        self.detection = result.builtins;
        self.custom_detection = result.custom;
        publish_detected(&self.detection);
        ctx.emit(AgentRegistryEvent::Changed);
    }

    pub fn is_builtin_visible(&self, agent: BuiltinAgent, ctx: &AppContext) -> bool {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return true;
        }
        !AgentWorkspaceSettings::as_ref(ctx)
            .hidden_builtin_agents
            .value()
            .iter()
            .any(|key| key == agent.settings_key())
    }

    pub fn set_builtin_visible(
        &mut self,
        agent: BuiltinAgent,
        visible: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return;
        }
        let mut hidden: Vec<String> = AgentWorkspaceSettings::as_ref(ctx)
            .hidden_builtin_agents
            .value()
            .iter()
            .filter(|key| key.as_str() != agent.settings_key())
            .cloned()
            .collect();
        if !visible {
            hidden.push(agent.settings_key().to_owned());
        }
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.hidden_builtin_agents.set_value(hidden, ctx));
        });
        ctx.emit(AgentRegistryEvent::Changed);
    }

    pub fn save_custom_agent(&mut self, agent: CustomAgent, ctx: &mut ModelContext<Self>) {
        let mut agents = custom_agents(ctx);
        match agents.iter_mut().find(|existing| existing.id == agent.id) {
            Some(existing) => *existing = agent,
            None => agents.push(agent),
        }
        self.store_custom_agents(agents, ctx);
    }

    pub fn delete_custom_agent(&mut self, id: &str, ctx: &mut ModelContext<Self>) {
        let mut agents = custom_agents(ctx);
        agents.retain(|agent| agent.id != id);
        self.custom_detection.remove(id);
        self.store_custom_agents(agents, ctx);
    }

    pub fn set_skip_permissions(
        &mut self,
        agent: &AgentId,
        enabled: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return;
        }
        let mut map = AgentWorkspaceSettings::as_ref(ctx)
            .skip_permissions
            .value()
            .clone();
        map.insert(agent.to_string(), enabled);
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.skip_permissions.set_value(map, ctx));
        });
        ctx.emit(AgentRegistryEvent::Changed);
    }

    pub fn set_extra_args(
        &mut self,
        agent: &AgentId,
        text: &str,
        ctx: &mut ModelContext<Self>,
    ) -> Result<(), InvalidExtraArgs> {
        let normalized = normalize_extra_args(text)?;
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return Ok(());
        }
        let mut map = AgentWorkspaceSettings::as_ref(ctx)
            .extra_args
            .value()
            .clone();
        match normalized {
            Some(args) => map.insert(agent.to_string(), args),
            None => map.remove(&agent.to_string()),
        };
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.extra_args.set_value(map, ctx));
        });
        ctx.emit(AgentRegistryEvent::Changed);
        Ok(())
    }

    fn store_custom_agents(&mut self, agents: Vec<CustomAgent>, ctx: &mut ModelContext<Self>) {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return;
        }
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.custom_agents.set_value(agents, ctx));
        });
        self.redetect(ctx);
    }
}

impl Entity for AgentRegistry {
    type Event = AgentRegistryEvent;
}

impl SingletonEntity for AgentRegistry {}

static DETECTED_BUILTINS: AtomicU32 = AtomicU32::new(0);

fn detected_bit(agent: BuiltinAgent) -> u32 {
    1 << (agent as u32)
}

pub fn detected_mask(detection: &HashMap<BuiltinAgent, DetectionState>) -> u32 {
    detection
        .iter()
        .filter(|(_, state)| matches!(state, DetectionState::Found(_)))
        .fold(0, |mask, (agent, _)| mask | detected_bit(*agent))
}

fn publish_detected(detection: &HashMap<BuiltinAgent, DetectionState>) {
    DETECTED_BUILTINS.store(detected_mask(detection), Ordering::Relaxed);
}

pub fn is_builtin_detected(agent: BuiltinAgent) -> bool {
    DETECTED_BUILTINS.load(Ordering::Relaxed) & detected_bit(agent) != 0
}

pub fn is_any_builtin_detected() -> bool {
    DETECTED_BUILTINS.load(Ordering::Relaxed) != 0
}

pub fn skip_permissions_enabled(skip_permissions: &HashMap<String, bool>, agent: &AgentId) -> bool {
    skip_permissions
        .get(&agent.to_string())
        .copied()
        .unwrap_or(true)
}

pub fn normalize_extra_args(text: &str) -> Result<Option<String>, InvalidExtraArgs> {
    let trimmed = text.trim();
    shell_words::split(trimmed).map_err(|err| InvalidExtraArgs(err.to_string()))?;
    Ok((!trimmed.is_empty()).then(|| trimmed.to_owned()))
}

pub fn custom_agents(ctx: &AppContext) -> Vec<CustomAgent> {
    if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
        return Vec::new();
    }
    AgentWorkspaceSettings::as_ref(ctx)
        .custom_agents
        .value()
        .clone()
}

pub fn build_launchers(
    detection: &HashMap<BuiltinAgent, DetectionState>,
    custom_detection: &HashMap<String, Option<PathBuf>>,
    hidden_builtins: &[String],
    custom_agents: &[CustomAgent],
) -> Vec<Launcher> {
    let builtins = BuiltinAgent::all()
        .filter(|agent| {
            !hidden_builtins
                .iter()
                .any(|key| key == agent.settings_key())
        })
        .filter_map(|agent| match detection.get(&agent) {
            Some(DetectionState::Found(path)) => Some(Launcher {
                id: AgentId::Builtin(agent),
                display_name: agent.display_name().to_owned(),
                command: agent.launch_command().to_owned(),
                supports_accounts: agent.supports_accounts(),
                executable: Some(path.clone()),
            }),
            Some(DetectionState::Pending | DetectionState::NotFound) | None => None,
        });
    let custom = custom_agents.iter().filter_map(|agent| {
        let path = custom_detection.get(&agent.id)?.clone()?;
        Some(Launcher {
            id: AgentId::Custom(agent.id.clone()),
            display_name: agent.name.clone(),
            command: agent.command.clone(),
            supports_accounts: agent.supports_accounts(),
            executable: Some(path),
        })
    });
    builtins.chain(custom).collect()
}

pub fn custom_agent_id(name: &str, existing: &[CustomAgent]) -> String {
    let mut slug = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c.to_ascii_lowercase());
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let slug = slug.trim_end_matches('-');
    let base = if slug.is_empty() { "agent" } else { slug };
    let taken = |id: &str| existing.iter().any(|agent| agent.id == id);
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or_else(|| base.to_owned())
}

pub fn parse_env_entries(text: &str) -> Result<BTreeMap<String, String>, CustomAgentError> {
    let mut env = BTreeMap::new();
    for entry in text.split([';', '\n']) {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let (key, value) = entry
            .split_once('=')
            .ok_or_else(|| CustomAgentError::InvalidEnvEntry(entry.to_owned()))?;
        let key = key.trim();
        if !is_valid_env_key(key) {
            return Err(CustomAgentError::InvalidEnvKey(key.to_owned()));
        }
        env.insert(key.to_owned(), value.trim().to_owned());
    }
    Ok(env)
}

pub fn format_env_entries(env: &BTreeMap<String, String>) -> String {
    env.iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join("; ")
}

fn is_valid_env_key(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CustomAgentDraft {
    pub id: Option<String>,
    pub name: String,
    pub command: String,
    pub detect: String,
    pub env: String,
    pub account_env: String,
}

impl CustomAgentDraft {
    pub fn from_agent(agent: &CustomAgent) -> Self {
        Self {
            id: Some(agent.id.clone()),
            name: agent.name.clone(),
            command: agent.command.clone(),
            detect: agent.detect.clone().unwrap_or_default(),
            env: format_env_entries(&agent.env),
            account_env: format_env_entries(&agent.account_env),
        }
    }

    pub fn build(&self, existing: &[CustomAgent]) -> Result<CustomAgent, CustomAgentError> {
        let name = self.name.trim();
        if name.is_empty() {
            return Err(CustomAgentError::MissingName);
        }
        let command = self.command.trim();
        if command.is_empty() {
            return Err(CustomAgentError::MissingCommand);
        }
        let detect = self.detect.trim();
        let id = match &self.id {
            Some(id) => id.clone(),
            None => custom_agent_id(name, existing),
        };
        Ok(CustomAgent {
            id,
            name: name.to_owned(),
            command: command.to_owned(),
            detect: (!detect.is_empty()).then(|| detect.to_owned()),
            env: parse_env_entries(&self.env)?,
            account_env: parse_env_entries(&self.account_env)?,
        })
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
