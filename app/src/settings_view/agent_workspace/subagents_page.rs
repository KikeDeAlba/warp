use warpui::keymap::ContextPredicate;
use warpui::{Action, AppContext, Element, Entity, TypedActionView, View, ViewContext, ViewHandle};

use super::{AgentWorkspacePageEvent, PageDescriptionWidget};
use crate::agent_workspace;
use crate::settings_view::settings_page::{
    MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle, SettingsWidget,
};
use crate::settings_view::{SettingsAction, SettingsSection};

#[derive(Clone, Debug)]
pub enum SubagentsPageAction {}

pub struct SubagentsPageView {
    page: PageType<Self>,
}

impl SubagentsPageView {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        let widgets: Vec<Box<dyn SettingsWidget<View = Self>>> =
            vec![Box::new(PageDescriptionWidget::new(
                "agent workspace subagents agents sync claude codex opencode antigravity",
                "Subagents from ~/.warp-oss/agents written in each agent CLI's format.",
            ))];
        Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Subagents"))),
        }
    }
}

pub fn init_actions_from_parent_view<T: Action + Clone>(
    _app: &mut AppContext,
    _context: &ContextPredicate,
    _builder: fn(SettingsAction) -> T,
) {
}

impl Entity for SubagentsPageView {
    type Event = AgentWorkspacePageEvent;
}

impl TypedActionView for SubagentsPageView {
    type Action = SubagentsPageAction;

    fn handle_action(&mut self, action: &Self::Action, _ctx: &mut ViewContext<Self>) {
        match *action {}
    }
}

impl View for SubagentsPageView {
    fn ui_name() -> &'static str {
        "SubagentsPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl SettingsPageMeta for SubagentsPageView {
    fn section() -> SettingsSection {
        SettingsSection::WorkspaceSubagents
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

impl From<ViewHandle<SubagentsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<SubagentsPageView>) -> Self {
        SettingsPageViewHandle::WorkspaceSubagents(view_handle)
    }
}
