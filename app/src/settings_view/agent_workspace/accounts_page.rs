use warpui::keymap::ContextPredicate;
use warpui::{Action, AppContext, Element, Entity, TypedActionView, View, ViewContext, ViewHandle};

use super::{AgentWorkspacePageEvent, PageDescriptionWidget};
use crate::agent_workspace;
use crate::settings_view::settings_page::{
    MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle, SettingsWidget,
};
use crate::settings_view::{SettingsAction, SettingsSection};

#[derive(Clone, Debug)]
pub enum AccountsPageAction {}

pub struct AccountsPageView {
    page: PageType<Self>,
}

impl AccountsPageView {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        let widgets: Vec<Box<dyn SettingsWidget<View = Self>>> =
            vec![Box::new(PageDescriptionWidget::new(
                "agent workspace accounts claude codex login config dir",
                "Accounts in ~/.warp-oss/accounts give each claude and codex tab its own login.",
            ))];
        Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Accounts"))),
        }
    }
}

pub fn init_actions_from_parent_view<T: Action + Clone>(
    _app: &mut AppContext,
    _context: &ContextPredicate,
    _builder: fn(SettingsAction) -> T,
) {
}

impl Entity for AccountsPageView {
    type Event = AgentWorkspacePageEvent;
}

impl TypedActionView for AccountsPageView {
    type Action = AccountsPageAction;

    fn handle_action(&mut self, action: &Self::Action, _ctx: &mut ViewContext<Self>) {
        match *action {}
    }
}

impl View for AccountsPageView {
    fn ui_name() -> &'static str {
        "AccountsPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl SettingsPageMeta for AccountsPageView {
    fn section() -> SettingsSection {
        SettingsSection::WorkspaceAccounts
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

impl From<ViewHandle<AccountsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<AccountsPageView>) -> Self {
        SettingsPageViewHandle::WorkspaceAccounts(view_handle)
    }
}
