use warpui::{Entity, SingletonEntity};

pub mod managed_block;
pub mod render;
pub mod targets;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RulesSyncEvent {
    Synced,
}

/// Renders `RULES.md` into every rules destination.
#[derive(Default)]
pub struct RulesSync;

impl RulesSync {
    pub fn new() -> Self {
        Self
    }
}

impl Entity for RulesSync {
    type Event = RulesSyncEvent;
}

impl SingletonEntity for RulesSync {}
