use std::collections::HashMap;
use std::path::PathBuf;

use warpui::{AppContext, Entity, ModelContext, SingletonEntity};

use super::ids::{AgentId, BuiltinAgent};

pub mod detect;

/// An entry of the new-tab menu.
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

/// Detected built-in agents and configured custom agents.
#[derive(Default)]
pub struct AgentRegistry {
    detection: HashMap<BuiltinAgent, DetectionState>,
}

impl AgentRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Launchers that are installed and enabled, in menu order.
    pub fn launchers(&self, _ctx: &AppContext) -> Vec<Launcher> {
        Vec::new()
    }

    pub fn detection(&self) -> &HashMap<BuiltinAgent, DetectionState> {
        &self.detection
    }

    pub fn redetect(&mut self, ctx: &mut ModelContext<Self>) {
        ctx.emit(AgentRegistryEvent::Changed);
    }
}

impl Entity for AgentRegistry {
    type Event = AgentRegistryEvent;
}

impl SingletonEntity for AgentRegistry {}
