use crate::agent_workspace::gaze::types::{Brain, GazeStatus};

pub const SHARED_CONSENT: &str = "shared with peers; will sync to them";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    Private,
    Shared,
    Unknown,
}

impl Sharing {
    pub fn needs_consent(self) -> bool {
        !matches!(self, Sharing::Private)
    }

    pub fn share_flag(self, consented: bool) -> bool {
        consented && self.needs_consent()
    }

    pub fn allows(self, consented: bool) -> bool {
        !self.needs_consent() || consented
    }

    pub fn destination_label(self, brain: &str) -> String {
        match self {
            Sharing::Shared => format!("{brain} (shared)"),
            Sharing::Private | Sharing::Unknown => brain.to_owned(),
        }
    }

    pub fn consent_message(self, brain: &str) -> Option<String> {
        match self {
            Sharing::Private => None,
            Sharing::Shared => Some(format!("{brain} is {SHARED_CONSENT}.")),
            Sharing::Unknown => Some(format!(
                "Could not confirm whether {brain} is shared with P2P peers, so it is treated as {SHARED_CONSENT}."
            )),
        }
    }

    pub fn consent_checkbox_label(self) -> String {
        format!("I understand: {SHARED_CONSENT}")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SharingSnapshot {
    shared_brains: Vec<String>,
    shared_projects: Option<Vec<String>>,
}

impl SharingSnapshot {
    pub fn new(brains: &[Brain], shared_projects: Option<Vec<String>>) -> Self {
        Self {
            shared_brains: brains
                .iter()
                .filter(|brain| brain.shared)
                .map(|brain| brain.name.clone())
                .collect(),
            shared_projects,
        }
    }

    pub fn sharing(&self, brain: &str) -> Sharing {
        let listed_shared = self.shared_brains.iter().any(|name| name == brain);
        match &self.shared_projects {
            _ if listed_shared => Sharing::Shared,
            Some(projects) if projects.iter().any(|project| project == brain) => Sharing::Shared,
            Some(_) => Sharing::Private,
            None => Sharing::Unknown,
        }
    }
}

pub fn shared_projects(status: &GazeStatus) -> Vec<String> {
    status.p2p.projects.clone()
}

#[cfg(test)]
#[path = "sharing_tests.rs"]
mod tests;
