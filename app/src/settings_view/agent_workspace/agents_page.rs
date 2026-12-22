use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;

use warpui::elements::{
    Container, CrossAxisAlignment, Expanded, Flex, MouseStateHandle, ParentElement, Text,
};
use warpui::fonts::{Properties, Weight};
use warpui::keymap::ContextPredicate;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::ui_components::switch::SwitchStateHandle;
use warpui::{
    Action, AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::AgentWorkspacePageEvent;
use super::custom_agent_modal::{CustomAgentModal, CustomAgentModalEvent, title};
use crate::agent_workspace;
use crate::agent_workspace::agents::{
    AgentRegistry, CustomAgentDraft, DetectionState, custom_agents,
};
use crate::agent_workspace::ids::BuiltinAgent;
use crate::agent_workspace::settings::{AgentWorkspaceSettings, CustomAgent};
use crate::appearance::Appearance;
use crate::modal::{Modal, ModalEvent, ModalViewState};
use crate::settings_view::settings_page::{
    CONTENT_FONT_SIZE, MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle,
    SettingsWidget,
};
use crate::settings_view::{SettingsAction, SettingsSection};
use crate::view_components::ToastFlavor;

#[derive(Clone, Debug, PartialEq)]
pub enum AgentsPageAction {
    Redetect,
    SetBuiltinVisible(BuiltinAgent, bool),
    OpenAddCustom,
    OpenEditCustom(String),
    RequestDeleteCustom(String),
    ConfirmDeleteCustom(String),
    CancelDelete,
}

#[derive(Default)]
struct CustomRowMouseStates {
    edit: MouseStateHandle,
    delete: MouseStateHandle,
    cancel_delete: MouseStateHandle,
}

pub struct AgentsPageView {
    page: PageType<Self>,
    modal: ModalViewState<Modal<CustomAgentModal>>,
    builtin_switches: HashMap<BuiltinAgent, SwitchStateHandle>,
    custom_mouse_states: RefCell<HashMap<String, CustomRowMouseStates>>,
    pending_delete: Option<String>,
    redetect_button: MouseStateHandle,
    add_button: MouseStateHandle,
}

impl AgentsPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let body = ctx.add_typed_action_view(CustomAgentModal::new);
        ctx.subscribe_to_view(&body, |me, _, event, ctx| {
            me.handle_custom_modal_event(event, ctx);
        });
        let modal = ctx.add_typed_action_view(|ctx| {
            Modal::new(Some("Add custom agent".to_owned()), body, ctx)
                .with_modal_style(UiComponentStyles {
                    width: Some(560.),
                    height: Some(560.),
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
                    height: Some(500.),
                    ..Default::default()
                })
                .with_background_opacity(100)
                .with_dismiss_on_click()
        });
        ctx.subscribe_to_view(&modal, |me, _, event, ctx| match event {
            ModalEvent::Close => me.close_modal(ctx),
        });

        if ctx.has_singleton_model::<AgentRegistry>() {
            let registry = AgentRegistry::handle(ctx);
            ctx.subscribe_to_model(&registry, |_, _, _, ctx| ctx.notify());
            registry.update(ctx, |registry, ctx| registry.ensure_detected(ctx));
        }
        if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            ctx.subscribe_to_model(&AgentWorkspaceSettings::handle(ctx), |_, _, _, ctx| {
                ctx.notify();
            });
        }

        let widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![
            Box::new(BuiltinAgentsWidget),
            Box::new(CustomAgentsWidget),
        ];
        Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Agents"))),
            modal: ModalViewState::new(modal),
            builtin_switches: BuiltinAgent::all()
                .map(|agent| (agent, SwitchStateHandle::default()))
                .collect(),
            custom_mouse_states: RefCell::new(HashMap::new()),
            pending_delete: None,
            redetect_button: Default::default(),
            add_button: Default::default(),
        }
    }

    pub fn get_modal_content(&self) -> Option<Box<dyn Element>> {
        self.modal.is_open().then(|| self.modal.render())
    }

    fn open_modal(&mut self, draft: CustomAgentDraft, ctx: &mut ViewContext<Self>) {
        self.pending_delete = None;
        self.modal.open();
        let title = title(&draft).to_owned();
        self.modal.view.update(ctx, |modal, ctx| {
            modal.set_title(Some(title));
            modal.body().update(ctx, |body, ctx| body.on_open(draft, ctx));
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

    fn handle_custom_modal_event(
        &mut self,
        event: &CustomAgentModalEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        let draft = match event {
            CustomAgentModalEvent::Close => {
                self.close_modal(ctx);
                return;
            }
            CustomAgentModalEvent::Submit(draft) => draft,
        };
        let existing = custom_agents(ctx);
        match draft.build(&existing) {
            Ok(agent) => {
                let message = format!("Custom agent {} saved", agent.name);
                if ctx.has_singleton_model::<AgentRegistry>() {
                    AgentRegistry::handle(ctx)
                        .update(ctx, |registry, ctx| registry.save_custom_agent(agent, ctx));
                }
                self.close_modal(ctx);
                ctx.emit(AgentWorkspacePageEvent::ShowToast {
                    message,
                    flavor: ToastFlavor::Success,
                });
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

    fn update_registry(
        &mut self,
        ctx: &mut ViewContext<Self>,
        update: impl FnOnce(&mut AgentRegistry, &mut warpui::ModelContext<AgentRegistry>),
    ) {
        if ctx.has_singleton_model::<AgentRegistry>() {
            AgentRegistry::handle(ctx).update(ctx, update);
        }
        ctx.notify();
    }
}

pub fn detection_label(state: Option<&DetectionState>) -> String {
    match state {
        Some(DetectionState::Found(path)) => path.display().to_string(),
        Some(DetectionState::NotFound) => "Not found".to_owned(),
        Some(DetectionState::Pending) | None => "Detecting…".to_owned(),
    }
}

pub fn custom_agent_details(
    agent: &CustomAgent,
    found: Option<&Option<PathBuf>>,
    detecting: bool,
) -> String {
    let detection = match found {
        Some(Some(path)) => path.display().to_string(),
        Some(None) => format!("{} not found", agent.detect_executable().unwrap_or("command")),
        None if detecting => "Detecting…".to_owned(),
        None => "Not detected yet".to_owned(),
    };
    let accounts = if agent.supports_accounts() {
        " · per account"
    } else {
        ""
    };
    format!("{} · {detection}{accounts}", agent.command)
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

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AgentsPageAction::Redetect => {
                self.update_registry(ctx, |registry, ctx| registry.redetect(ctx))
            }
            AgentsPageAction::SetBuiltinVisible(agent, visible) => {
                let (agent, visible) = (*agent, *visible);
                self.update_registry(ctx, move |registry, ctx| {
                    registry.set_builtin_visible(agent, visible, ctx)
                });
            }
            AgentsPageAction::OpenAddCustom => self.open_modal(CustomAgentDraft::default(), ctx),
            AgentsPageAction::OpenEditCustom(id) => {
                if let Some(agent) = custom_agents(ctx).iter().find(|agent| &agent.id == id) {
                    self.open_modal(CustomAgentDraft::from_agent(agent), ctx);
                }
            }
            AgentsPageAction::RequestDeleteCustom(id) => {
                self.pending_delete = Some(id.clone());
                ctx.notify();
            }
            AgentsPageAction::ConfirmDeleteCustom(id) => {
                self.pending_delete = None;
                let id = id.clone();
                self.update_registry(ctx, move |registry, ctx| {
                    registry.delete_custom_agent(&id, ctx)
                });
            }
            AgentsPageAction::CancelDelete => {
                self.pending_delete = None;
                ctx.notify();
            }
        }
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

fn action_button(
    label: &str,
    variant: ButtonVariant,
    mouse_state: &MouseStateHandle,
    action: AgentsPageAction,
    appearance: &Appearance,
) -> Box<dyn Element> {
    Container::new(
        appearance
            .ui_builder()
            .button(variant, mouse_state.clone())
            .with_text_label(label.to_owned())
            .with_style(UiComponentStyles {
                font_size: Some(12.),
                padding: Some(Coords::uniform(4.).left(8.).right(8.)),
                ..Default::default()
            })
            .build()
            .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
            .finish(),
    )
    .with_margin_left(6.)
    .finish()
}

fn row(
    title: String,
    details: String,
    trailing: Box<dyn Element>,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    let info = Flex::column()
        .with_child(
            Container::new(
                Text::new(title, appearance.ui_font_family(), CONTENT_FONT_SIZE + 1.)
                    .with_color(theme.active_ui_text_color().into())
                    .with_style(Properties::default().weight(Weight::Bold))
                    .finish(),
            )
            .with_margin_bottom(2.)
            .finish(),
        )
        .with_child(
            Text::new(details, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                .with_color(theme.sub_text_color(theme.background()).into())
                .finish(),
        )
        .finish();
    Container::new(
        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(Expanded::new(1., info).finish())
            .with_child(trailing)
            .finish(),
    )
    .with_padding_top(8.)
    .with_padding_bottom(8.)
    .finish()
}

fn section_header(
    description: &str,
    button: Box<dyn Element>,
    appearance: &Appearance,
) -> Box<dyn Element> {
    Container::new(
        Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(
                Expanded::new(
                    1.,
                    Text::new(
                        description.to_owned(),
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE,
                    )
                    .with_color(appearance.theme().nonactive_ui_text_color().into())
                    .finish(),
                )
                .finish(),
            )
            .with_child(button)
            .finish(),
    )
    .with_margin_bottom(8.)
    .finish()
}

struct BuiltinAgentsWidget;

impl SettingsWidget for BuiltinAgentsWidget {
    type View = AgentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace agents claude codex opencode cursor antigravity gemini detect re-detect path show in new tab menu"
    }

    fn render(
        &self,
        view: &AgentsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let registry = app
            .has_singleton_model::<AgentRegistry>()
            .then(|| AgentRegistry::as_ref(app));
        let mut column = Flex::column().with_child(section_header(
            "Agent CLIs found in your shell PATH. Hidden agents stay out of the new-tab menu.",
            action_button(
                "Re-detect",
                ButtonVariant::Secondary,
                &view.redetect_button,
                AgentsPageAction::Redetect,
                appearance,
            ),
            appearance,
        ));
        for agent in BuiltinAgent::all() {
            let state = registry.and_then(|registry| registry.detection().get(&agent));
            let visible = registry.is_none_or(|registry| registry.is_builtin_visible(agent, app));
            let switch = appearance
                .ui_builder()
                .switch(view.builtin_switches[&agent].clone())
                .check(visible)
                .build()
                .on_click(move |ctx, _, _| {
                    ctx.dispatch_typed_action(AgentsPageAction::SetBuiltinVisible(
                        agent, !visible,
                    ));
                })
                .finish();
            let trailing = Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(
                    Container::new(
                        Text::new(
                            "Show in new-tab menu",
                            appearance.ui_font_family(),
                            CONTENT_FONT_SIZE,
                        )
                        .with_color(appearance.theme().active_ui_text_color().into())
                        .finish(),
                    )
                    .with_margin_right(8.)
                    .finish(),
                )
                .with_child(switch)
                .finish();
            column.add_child(row(
                format!("{} ({})", agent.display_name(), agent.executable()),
                detection_label(state),
                trailing,
                appearance,
            ));
        }
        Container::new(column.finish())
            .with_padding_bottom(16.)
            .finish()
    }
}

struct CustomAgentsWidget;

impl SettingsWidget for CustomAgentsWidget {
    type View = AgentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace custom agents add edit delete command environment env account"
    }

    fn render(
        &self,
        view: &AgentsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let registry = app
            .has_singleton_model::<AgentRegistry>()
            .then(|| AgentRegistry::as_ref(app));
        let detecting = registry.is_some_and(|registry| registry.is_detecting());
        let agents = custom_agents(app);
        let mut column = Flex::column().with_child(section_header(
            "Custom agents appear in the new-tab menu when their executable is found.",
            action_button(
                "Add custom agent",
                ButtonVariant::Accent,
                &view.add_button,
                AgentsPageAction::OpenAddCustom,
                appearance,
            ),
            appearance,
        ));
        if agents.is_empty() {
            column.add_child(
                Text::new(
                    "No custom agents.",
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(
                    appearance
                        .theme()
                        .sub_text_color(appearance.theme().background())
                        .into(),
                )
                .finish(),
            );
        }
        let mut mouse_states = view.custom_mouse_states.borrow_mut();
        mouse_states.retain(|id, _| agents.iter().any(|agent| &agent.id == id));
        for agent in &agents {
            let mouse = mouse_states.entry(agent.id.clone()).or_default();
            let mut buttons = Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
            if view.pending_delete.as_ref() == Some(&agent.id) {
                buttons.add_child(action_button(
                    "Cancel",
                    ButtonVariant::Secondary,
                    &mouse.cancel_delete,
                    AgentsPageAction::CancelDelete,
                    appearance,
                ));
                buttons.add_child(action_button(
                    "Delete",
                    ButtonVariant::Accent,
                    &mouse.delete,
                    AgentsPageAction::ConfirmDeleteCustom(agent.id.clone()),
                    appearance,
                ));
            } else {
                buttons.add_child(action_button(
                    "Edit",
                    ButtonVariant::Secondary,
                    &mouse.edit,
                    AgentsPageAction::OpenEditCustom(agent.id.clone()),
                    appearance,
                ));
                buttons.add_child(action_button(
                    "Delete",
                    ButtonVariant::Secondary,
                    &mouse.delete,
                    AgentsPageAction::RequestDeleteCustom(agent.id.clone()),
                    appearance,
                ));
            }
            let found = registry.and_then(|registry| registry.custom_detection().get(&agent.id));
            column.add_child(row(
                agent.name.clone(),
                custom_agent_details(agent, found, detecting),
                buttons.finish(),
                appearance,
            ));
        }
        Container::new(column.finish())
            .with_padding_bottom(16.)
            .finish()
    }
}

#[cfg(test)]
#[path = "agents_page_tests.rs"]
mod tests;
