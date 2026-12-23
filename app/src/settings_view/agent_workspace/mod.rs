//! Settings pages of the agent workspace umbrella. Each page owns its file; this module only
//! declares them and holds what they share.

use std::marker::PhantomData;
use std::path::PathBuf;

use warpui::elements::{Element, Text};
use warpui::{AppContext, View};

use super::settings_page::{CONTENT_FONT_SIZE, SettingsWidget};
use crate::appearance::Appearance;
use crate::view_components::ToastFlavor;

pub mod account_name_modal;
pub mod accounts_page;
pub mod agents_page;
pub mod brain_detail_view;
pub mod brain_merge_modal;
pub mod brain_name_modal;
pub mod brains_page;
pub mod custom_agent_modal;
pub mod rules_page;
pub mod subagent_form_modal;
pub mod subagents_page;

/// Events every agent workspace page can emit; the settings view forwards them.
#[derive(Clone, Debug, PartialEq)]
pub enum AgentWorkspacePageEvent {
    FocusModal,
    OpenFile(PathBuf),
    ShowToast {
        message: String,
        flavor: ToastFlavor,
    },
}

/// A searchable paragraph describing a page.
pub(crate) struct PageDescriptionWidget<V> {
    search_terms: &'static str,
    description: &'static str,
    view: PhantomData<fn() -> V>,
}

impl<V> PageDescriptionWidget<V> {
    pub(crate) fn new(search_terms: &'static str, description: &'static str) -> Self {
        Self {
            search_terms,
            description,
            view: PhantomData,
        }
    }
}

impl<V: View> SettingsWidget for PageDescriptionWidget<V> {
    type View = V;

    fn search_terms(&self) -> &str {
        self.search_terms
    }

    fn render(&self, _view: &V, appearance: &Appearance, _app: &AppContext) -> Box<dyn Element> {
        Text::new(
            self.description,
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE,
        )
        .with_color(appearance.theme().nonactive_ui_text_color().into())
        .finish()
    }
}
