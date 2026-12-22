use warpui::keymap::ContextPredicate;
use warpui::{Action, AppContext, Element, Entity, TypedActionView, View, ViewContext, ViewHandle};

use super::{AgentWorkspacePageEvent, PageDescriptionWidget};
use crate::agent_workspace;
use crate::settings_view::settings_page::{
    MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle, SettingsWidget,
};
use crate::settings_view::{SettingsAction, SettingsSection};

#[derive(Clone, Debug)]
pub enum AgentsPageAction {}

pub struct AgentsPageView {
    page: PageType<Self>,
}

impl AgentsPageView {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        let widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![Box::new(
            PageDescriptionWidget::new(
                "agent workspace agents claude codex opencode cursor antigravity gemini custom new tab menu detect",
                "Agent CLIs offered in the new-tab menu, detected in your shell PATH, plus custom agents.",
            ),
        )];
        Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Agents"))),
        }
    }
}

pub fn init_actions_from_parent_view<T: Action + Clone>(
    _app: &mut AppContext,
    _context: &ContextPredicate,
    _builder: fn(SettingsAction) -> T,
) {
}

impl Entity for AgentsPageView {
    type Event = AgentWorkspacePageEvent;
}

impl TypedActionView for AgentsPageView {
    type Action = AgentsPageAction;

    fn handle_action(&mut self, action: &Self::Action, _ctx: &mut ViewContext<Self>) {
        match *action {}
    }
}

impl View for AgentsPageView {
    fn ui_name() -> &'static str {
        "AgentsPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl SettingsPageMeta for AgentsPageView {
    fn section() -> SettingsSection {
        SettingsSection::WorkspaceAgents
    }

    fn should_render(&self, _ctx: &AppContext) -> bool {
        agent_workspace::is_enabled()
    }

    fn update_filter(&mut self, query: &str, ctx: &mut ViewContext<Self>) -> MatchData {
        self.page.update_filter(query, ctx)
    }

    fn scroll_to_widget(&mut self, widget_id: &'static str) {
        self.page.scroll_to_widget(widget_id)
    }

    fn clear_highlighted_widget(&mut self) {
        self.page.clear_highlighted_widget();
    }
}

impl From<ViewHandle<AgentsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<AgentsPageView>) -> Self {
        SettingsPageViewHandle::WorkspaceAgents(view_handle)
    }
}
