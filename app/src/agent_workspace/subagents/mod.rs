use warpui::{Entity, SingletonEntity};

pub mod antigravity;
pub mod claude;
pub mod codex;
pub mod manifest;
pub mod opencode;
pub mod source;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubagentSyncEvent {
    Synced,
}

/// Writes the subagents source folder into every CLI's format.
#[derive(Default)]
pub struct SubagentSync;

impl SubagentSync {
    pub fn new() -> Self {
        Self
    }
}

impl Entity for SubagentSync {
    type Event = SubagentSyncEvent;
}

impl SingletonEntity for SubagentSync {}
