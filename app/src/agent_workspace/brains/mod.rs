use warpui::{Entity, SingletonEntity};

pub mod lifecycle;
pub mod session_file;
pub mod tab_menu;

pub use tab_menu::{BrainsTabAction, handle_tab_action, tab_menu_items};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsModelEvent {
    Changed,
}

/// Cached brain list, pending notes and gaze availability.
#[derive(Default)]
pub struct BrainsModel;

impl BrainsModel {
    pub fn new() -> Self {
        Self
    }
}

impl Entity for BrainsModel {
    type Event = BrainsModelEvent;
}

impl SingletonEntity for BrainsModel {}
