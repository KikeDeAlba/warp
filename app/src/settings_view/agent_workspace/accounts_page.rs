use std::cell::RefCell;
use std::collections::HashMap;

use warpui::elements::{
    ChildView, Container, CrossAxisAlignment, Expanded, Flex, MouseStateHandle, ParentElement, Text,
};
use warpui::fonts::{Properties, Weight};
use warpui::keymap::ContextPredicate;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    Action, AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::AgentWorkspacePageEvent;
use super::account_name_modal::{AccountNameModal, AccountNameModalEvent, AccountNameModalMode};
use crate::agent_workspace;
use crate::agent_workspace::accounts::fs::{ImportKind, global_links_into};
use crate::agent_workspace::accounts::{Account, AccountStore, AccountStoreEvent, SetupStatus};
use crate::agent_workspace::ids::{AccountName, AgentId, BuiltinAgent};
use crate::agent_workspace::new_tab::LaunchSpec;
use crate::agent_workspace::session::AgentWorkspaceModel;
use crate::agent_workspace::settings::AgentWorkspaceSettings;
use crate::agent_workspace::workspace_actions::AgentWorkspaceAction;
use crate::appearance::Appearance;
use crate::modal::{Modal, ModalEvent, ModalViewState};
use crate::settings_view::settings_page::{
    CONTENT_FONT_SIZE, LocalOnlyIconState, MatchData, PageTitle, PageType, SettingsPageMeta,
    SettingsPageViewHandle, SettingsWidget, render_body_item,
};
use crate::settings_view::{SettingsAction, SettingsSection, ToggleState};
use crate::view_components::{Dropdown, DropdownItem, ToastFlavor};
use crate::workspace::WorkspaceAction;

const NO_DEFAULT_LABEL: &str = "None (global login)";

#[derive(Clone, Debug, PartialEq)]
pub enum AccountsPageAction {
    OpenCreate,
    OpenImport,
    OpenRename(AccountName),
    RequestDelete(AccountName),
    ConfirmDelete(AccountName),
    CancelDelete,
    RetrySetup(AccountName),
    SetDefault(Option<AccountName>),
}

#[derive(Default)]
struct AccountRowMouseStates {
    login_claude: MouseStateHandle,
    login_codex: MouseStateHandle,
    retry: MouseStateHandle,
    rename: MouseStateHandle,
    delete: MouseStateHandle,
    cancel_delete: MouseStateHandle,
}

pub struct AccountsPageView {
    page: PageType<Self>,
    modal: ModalViewState<Modal<AccountNameModal>>,
    default_dropdown: ViewHandle<Dropdown<AccountsPageAction>>,
    row_mouse_states: RefCell<HashMap<AccountName, AccountRowMouseStates>>,
    pending_delete: Option<AccountName>,
    pending_delete_links: Vec<&'static str>,
    add_button: MouseStateHandle,
    import_button: MouseStateHandle,
}

impl AccountsPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let body = ctx.add_typed_action_view(AccountNameModal::new);
        ctx.subscribe_to_view(&body, |me, _, event, ctx| {
            me.handle_name_modal_event(event, ctx);
        });
        let modal = ctx.add_typed_action_view(|ctx| {
            Modal::new(Some(AccountNameModalMode::Create.title()), body, ctx)
                .with_modal_style(UiComponentStyles {
                    width: Some(520.),
                    height: Some(420.),
                    ..Default::default()
                })
                .with_header_style(UiComponentStyles {
                    padding: Some(Coords {
                        top: 24.,
                        bottom: 0.,
                        left: 24.,
                        right: 24.,
                    }),
                    font_size: Some(16.),
                    font_weight: Some(Weight::Bold),
                    ..Default::default()
                })
                .with_body_style(UiComponentStyles {
                    padding: Some(Coords {
                        top: 16.,
                        bottom: 24.,
                        left: 24.,
                        right: 24.,
                    }),
                    height: Some(360.),
                    ..Default::default()
                })
                .with_background_opacity(100)
                .with_dismiss_on_click()
        });
        ctx.subscribe_to_view(&modal, |me, _, event, ctx| match event {
            ModalEvent::Close => me.close_modal(ctx),
        });

        let default_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(240.);
            dropdown
        });

        if ctx.has_singleton_model::<AccountStore>() {
            let store = AccountStore::handle(ctx);
            ctx.subscribe_to_model(&store, |me, _, event, ctx| {
                if let AccountStoreEvent::ImportFinished { name, result } = event {
                    let (message, flavor) = match result {
                        Ok(kind) => (import_message(name, *kind), ToastFlavor::Success),
                        Err(err) => (format!("Import failed: {err}"), ToastFlavor::Error),
                    };
                    me.toast(message, flavor, ctx);
                }
                me.refresh_default_dropdown(ctx);
                ctx.notify();
            });
            ctx.observe(&store, |_, _, ctx| ctx.notify());
            store.update(ctx, |store, ctx| store.ensure_loaded(ctx));
        }
        if ctx.has_singleton_model::<AgentWorkspaceModel>() {
            ctx.subscribe_to_model(&AgentWorkspaceModel::handle(ctx), |_, _, _, ctx| {
                ctx.notify();
            });
        }
        if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            ctx.subscribe_to_model(&AgentWorkspaceSettings::handle(ctx), |me, _, _, ctx| {
                me.refresh_default_dropdown(ctx);
                ctx.notify();
            });
        }

        let widgets: Vec<Box<dyn SettingsWidget<View = Self>>> =
            vec![Box::new(AccountsListWidget), Box::new(DefaultAccountWidget)];
        let mut view = Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Accounts"))),
            modal: ModalViewState::new(modal),
            default_dropdown,
            row_mouse_states: RefCell::new(HashMap::new()),
            pending_delete: None,
            pending_delete_links: Vec::new(),
            add_button: Default::default(),
            import_button: Default::default(),
        };
        view.refresh_default_dropdown(ctx);
        view
    }

    pub fn get_modal_content(&self) -> Option<Box<dyn Element>> {
        self.modal.is_open().then(|| self.modal.render())
    }

    fn accounts<'a>(&self, app: &'a AppContext) -> &'a [Account] {
        if app.has_singleton_model::<AccountStore>() {
            AccountStore::as_ref(app).accounts()
        } else {
            &[]
        }
    }

    fn refresh_default_dropdown(&mut self, ctx: &mut ViewContext<Self>) {
        if !ctx.has_singleton_model::<AccountStore>() {
            return;
        }
        let store = AccountStore::as_ref(ctx);
        let current = store.default_account(ctx);
        let mut items = vec![DropdownItem::new(
            NO_DEFAULT_LABEL,
            AccountsPageAction::SetDefault(None),
        )];
        items.extend(store.accounts().iter().map(|account| {
            DropdownItem::new(
                account.name.to_string(),
                AccountsPageAction::SetDefault(Some(account.name.clone())),
            )
        }));
        let known = current
            .as_ref()
            .is_some_and(|name| store.get(name).is_some());
        let selected = AccountsPageAction::SetDefault(current.filter(|_| known));
        self.default_dropdown.update(ctx, |dropdown, ctx| {
            dropdown.set_items(items, ctx);
            dropdown.set_selected_by_action(selected, ctx);
        });
    }

    fn open_modal(&mut self, mode: AccountNameModalMode, ctx: &mut ViewContext<Self>) {
        self.pending_delete = None;
        self.modal.open();
        let title = mode.title();
        self.modal.view.update(ctx, |modal, ctx| {
            modal.set_title(Some(title));
            modal
                .body()
                .update(ctx, |body, ctx| body.on_open(mode, ctx));
        });
        ctx.notify();
    }

    fn close_modal(&mut self, ctx: &mut ViewContext<Self>) {
        self.modal.close();
        self.modal.view.update(ctx, |modal, ctx| {
            modal.body().update(ctx, |body, ctx| body.on_close(ctx));
        });
        ctx.emit(AgentWorkspacePageEvent::FocusModal);
        ctx.notify();
    }

    fn toast(&self, message: String, flavor: ToastFlavor, ctx: &mut ViewContext<Self>) {
        ctx.emit(AgentWorkspacePageEvent::ShowToast { message, flavor });
    }

    fn handle_name_modal_event(
        &mut self,
        event: &AccountNameModalEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        let (mode, name, path) = match event {
            AccountNameModalEvent::Close => {
                self.close_modal(ctx);
                return;
            }
            AccountNameModalEvent::Submit { mode, name, path } => (mode, name, path),
        };
        if !ctx.has_singleton_model::<AccountStore>() {
            return;
        }
        let store = AccountStore::handle(ctx);
        let result = match mode {
            AccountNameModalMode::Create => store
                .update(ctx, |store, ctx| store.create(name, ctx))
                .map(|name| format!("Account {name} created")),
            AccountNameModalMode::Rename { from } => store
                .update(ctx, |store, ctx| store.rename(from, name, ctx))
                .map(|name| {
                    format!("Account renamed to {name}. Run /login in Claude for this account.")
                }),
            AccountNameModalMode::Import => {
                let Some(path) = path.clone() else {
                    return;
                };
                store
                    .update(ctx, |store, ctx| store.import(&path, name, ctx))
                    .map(|name| format!("Importing into account {name}…"))
            }
        };
        let flavor = if matches!(mode, AccountNameModalMode::Import) {
            ToastFlavor::Default
        } else {
            ToastFlavor::Success
        };
        match result {
            Ok(message) => {
                self.close_modal(ctx);
                self.toast(message, flavor, ctx);
            }
            Err(err) => {
                let message = err.to_string();
                self.modal.view.update(ctx, |modal, ctx| {
                    modal
                        .body()
                        .update(ctx, |body, ctx| body.set_error(message, ctx));
                });
            }
        }
    }

    fn confirm_delete(&mut self, name: &AccountName, ctx: &mut ViewContext<Self>) {
        self.pending_delete = None;
        if !ctx.has_singleton_model::<AccountStore>() {
            return;
        }
        let result = AccountStore::handle(ctx).update(ctx, |store, ctx| store.trash(name, ctx));
        match result {
            Ok(_) => self.toast(
                format!("Account {name} moved to accounts/.trash"),
                ToastFlavor::Success,
                ctx,
            ),
            Err(err) => self.toast(err.to_string(), ToastFlavor::Error, ctx),
        }
        ctx.notify();
    }
}

pub fn import_message(name: &AccountName, kind: ImportKind) -> String {
    match kind {
        ImportKind::Account => format!("Folder imported as account {name}"),
        ImportKind::Agent(agent) => format!(
            "Folder imported as the {} folder of account {name}",
            agent.as_arg()
        ),
    }
}

pub fn setup_label(status: &SetupStatus) -> String {
    match status {
        SetupStatus::Unknown => "gaze setup: not run in this session".to_owned(),
        SetupStatus::Running => "gaze setup: running…".to_owned(),
        SetupStatus::Done => "gaze setup: done".to_owned(),
        SetupStatus::Failed(reason) => format!("gaze setup failed: {reason}"),
        SetupStatus::GazeMissing => "gaze setup: gaze not found".to_owned(),
    }
}

fn global_links_to_account(name: &AccountName, ctx: &AppContext) -> Vec<&'static str> {
    if !ctx.has_singleton_model::<AccountStore>() {
        return Vec::new();
    }
    let (Some(account), Some(home)) = (AccountStore::as_ref(ctx).get(name), dirs::home_dir())
    else {
        return Vec::new();
    };
    global_links_into(&account.dir, &home)
}

pub fn delete_link_warning(links: &[&str]) -> Option<String> {
    let names: Vec<String> = links.iter().map(|link| format!("~/{link}")).collect();
    match names.as_slice() {
        [] => None,
        [one] => Some(format!(
            "{one} is a symlink into this account. Moving it to trash leaves {one} broken."
        )),
        many => Some(format!(
            "{} are symlinks into this account. Moving it to trash leaves them broken.",
            many.join(" and ")
        )),
    }
}

pub fn account_details(account: &Account, tabs: usize) -> String {
    let mark = |present: bool| if present { "yes" } else { "missing" };
    let tabs = match tabs {
        0 => "no open tabs".to_owned(),
        1 => "1 open tab".to_owned(),
        n => format!("{n} open tabs"),
    };
    format!(
        "claude: {} · codex: {} · {tabs} · {}",
        mark(account.has_claude),
        mark(account.has_codex),
        setup_label(&account.setup)
    )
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

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AccountsPageAction::OpenCreate => self.open_modal(AccountNameModalMode::Create, ctx),
            AccountsPageAction::OpenImport => self.open_modal(AccountNameModalMode::Import, ctx),
            AccountsPageAction::OpenRename(name) => {
                self.open_modal(AccountNameModalMode::Rename { from: name.clone() }, ctx)
            }
            AccountsPageAction::RequestDelete(name) => {
                self.pending_delete_links = global_links_to_account(name, ctx);
                self.pending_delete = Some(name.clone());
                ctx.notify();
            }
            AccountsPageAction::ConfirmDelete(name) => self.confirm_delete(name, ctx),
            AccountsPageAction::CancelDelete => {
                self.pending_delete = None;
                ctx.notify();
            }
            AccountsPageAction::RetrySetup(name) => {
                if ctx.has_singleton_model::<AccountStore>() {
                    AccountStore::handle(ctx)
                        .update(ctx, |store, ctx| store.retry_setup(name, ctx));
                }
            }
            AccountsPageAction::SetDefault(name) => {
                if ctx.has_singleton_model::<AccountStore>() {
                    let name = name.clone();
                    AccountStore::handle(ctx)
                        .update(ctx, |store, ctx| store.set_default_account(name, ctx));
                }
            }
        }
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

fn small_button_style() -> UiComponentStyles {
    UiComponentStyles {
        font_size: Some(12.),
        padding: Some(Coords::uniform(4.).left(8.).right(8.)),
        ..Default::default()
    }
}

fn action_button(
    label: &str,
    variant: ButtonVariant,
    mouse_state: &MouseStateHandle,
    disabled: bool,
    action: AccountsPageAction,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let mut button = appearance
        .ui_builder()
        .button(variant, mouse_state.clone())
        .with_text_label(label.to_owned())
        .with_style(small_button_style());
    if disabled {
        return Container::new(button.disabled().build().finish())
            .with_margin_left(6.)
            .finish();
    }
    button = button.with_style(small_button_style());
    Container::new(
        button
            .build()
            .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
            .finish(),
    )
    .with_margin_left(6.)
    .finish()
}

/// Launch spec of the "Log in" button: the agent in a new tab with the account's config dir.
pub fn login_spec(agent: BuiltinAgent, account: &AccountName) -> LaunchSpec {
    LaunchSpec::new(AgentId::Builtin(agent), Some(account.clone()))
}

fn login_button(
    agent: BuiltinAgent,
    account: &AccountName,
    mouse_state: &MouseStateHandle,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let spec = login_spec(agent, account);
    Container::new(
        appearance
            .ui_builder()
            .button(ButtonVariant::Secondary, mouse_state.clone())
            .with_text_label(format!("Log in {}", agent.executable()))
            .with_style(small_button_style())
            .build()
            .on_click(move |ctx, _, _| {
                ctx.dispatch_typed_action(WorkspaceAction::AgentWorkspace(
                    AgentWorkspaceAction::NewTab(spec.clone()),
                ));
            })
            .finish(),
    )
    .with_margin_left(6.)
    .finish()
}

struct AccountsListWidget;

impl AccountsListWidget {
    fn render_row(
        view: &AccountsPageView,
        account: &Account,
        tabs: usize,
        mouse: &AccountRowMouseStates,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let in_use = tabs > 0;
        let name = Text::new(
            account.name.to_string(),
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE + 1.,
        )
        .with_color(theme.active_ui_text_color().into())
        .with_style(Properties::default().weight(Weight::Bold))
        .finish();
        let details = Text::new(
            account_details(account, tabs),
            appearance.ui_font_family(),
            CONTENT_FONT_SIZE,
        )
        .with_color(theme.sub_text_color(theme.background()).into())
        .finish();
        let mut info = Flex::column()
            .with_child(Container::new(name).with_margin_bottom(2.).finish())
            .with_child(details);
        if view.pending_delete.as_ref() == Some(&account.name)
            && let Some(warning) = delete_link_warning(&view.pending_delete_links)
        {
            info.add_child(
                Container::new(
                    Text::new(warning, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                        .with_color(theme.ui_warning_color())
                        .finish(),
                )
                .with_margin_top(2.)
                .finish(),
            );
        }
        let info = info.finish();

        let mut buttons = Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
        if view.pending_delete.as_ref() == Some(&account.name) {
            buttons.add_child(action_button(
                "Cancel",
                ButtonVariant::Secondary,
                &mouse.cancel_delete,
                false,
                AccountsPageAction::CancelDelete,
                appearance,
            ));
            buttons.add_child(action_button(
                "Move to trash",
                ButtonVariant::Accent,
                &mouse.delete,
                in_use,
                AccountsPageAction::ConfirmDelete(account.name.clone()),
                appearance,
            ));
        } else {
            buttons.add_child(login_button(
                BuiltinAgent::Claude,
                &account.name,
                &mouse.login_claude,
                appearance,
            ));
            buttons.add_child(login_button(
                BuiltinAgent::Codex,
                &account.name,
                &mouse.login_codex,
                appearance,
            ));
            if matches!(
                account.setup,
                SetupStatus::Failed(_) | SetupStatus::GazeMissing
            ) {
                buttons.add_child(action_button(
                    "Retry setup",
                    ButtonVariant::Secondary,
                    &mouse.retry,
                    false,
                    AccountsPageAction::RetrySetup(account.name.clone()),
                    appearance,
                ));
            }
            buttons.add_child(action_button(
                "Rename",
                ButtonVariant::Secondary,
                &mouse.rename,
                in_use,
                AccountsPageAction::OpenRename(account.name.clone()),
                appearance,
            ));
            buttons.add_child(action_button(
                "Delete",
                ButtonVariant::Secondary,
                &mouse.delete,
                in_use,
                AccountsPageAction::RequestDelete(account.name.clone()),
                appearance,
            ));
        }

        Container::new(
            Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(Expanded::new(1., info).finish())
                .with_child(buttons.finish())
                .finish(),
        )
        .with_padding_top(8.)
        .with_padding_bottom(8.)
        .finish()
    }
}

impl SettingsWidget for AccountsListWidget {
    type View = AccountsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace accounts account claude codex login add import rename delete trash gaze setup"
    }

    fn render(
        &self,
        view: &AccountsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let accounts = view.accounts(app);
        let store = app
            .has_singleton_model::<AccountStore>()
            .then(|| AccountStore::as_ref(app));

        let header = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(
                Expanded::new(
                    1.,
                    Text::new(
                        "Each account has its own claude and codex folders in ~/.warp-oss/accounts. OpenCode, Cursor, Antigravity and Gemini use their global login.",
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE,
                    )
                    .with_color(theme.nonactive_ui_text_color().into())
                    .finish(),
                )
                .finish(),
            )
            .with_child(action_button(
                "Import folder…",
                ButtonVariant::Secondary,
                &view.import_button,
                false,
                AccountsPageAction::OpenImport,
                appearance,
            ))
            .with_child(action_button(
                "Add account",
                ButtonVariant::Accent,
                &view.add_button,
                false,
                AccountsPageAction::OpenCreate,
                appearance,
            ))
            .finish();

        let mut column =
            Flex::column().with_child(Container::new(header).with_margin_bottom(8.).finish());
        if accounts.is_empty() {
            column.add_child(
                Text::new(
                    "No accounts yet.",
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(theme.sub_text_color(theme.background()).into())
                .finish(),
            );
        }
        let mut mouse_states = view.row_mouse_states.borrow_mut();
        mouse_states.retain(|name, _| accounts.iter().any(|a| &a.name == name));
        for account in accounts {
            let tabs = store.map_or(0, |store| store.sessions_using(&account.name, app));
            let mouse = mouse_states.entry(account.name.clone()).or_default();
            column.add_child(AccountsListWidget::render_row(
                view, account, tabs, mouse, appearance,
            ));
        }
        Container::new(column.finish())
            .with_padding_bottom(16.)
            .finish()
    }
}

struct DefaultAccountWidget;

impl SettingsWidget for DefaultAccountWidget {
    type View = AccountsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace default account global login terminal tabs"
    }

    fn render(
        &self,
        view: &AccountsPageView,
        appearance: &Appearance,
        _app: &AppContext,
    ) -> Box<dyn Element> {
        render_body_item::<AccountsPageAction>(
            "Default account".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            ChildView::new(&view.default_dropdown).finish(),
            Some("Used by Terminal tabs and by agent tabs opened without an account.".to_owned()),
        )
    }
}

#[cfg(test)]
#[path = "accounts_page_tests.rs"]
mod tests;
