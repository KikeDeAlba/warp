use warp_editor::editor::NavigationKey;
use warpui::elements::{
    ChildView, Container, CrossAxisAlignment, Empty, Expanded, Flex, MainAxisSize,
    MouseStateHandle, ParentElement, Text,
};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use crate::agent_workspace::agents::CustomAgentDraft;
use crate::appearance::Appearance;
use crate::editor::{
    EditorView, Event as EditorEvent, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions,
    TextOptions,
};

const LABEL_FONT_SIZE: f32 = 12.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CustomAgentField {
    Name,
    Command,
    Detect,
    Env,
    AccountEnv,
}

impl CustomAgentField {
    pub const ALL: [CustomAgentField; 5] = [
        CustomAgentField::Name,
        CustomAgentField::Command,
        CustomAgentField::Detect,
        CustomAgentField::Env,
        CustomAgentField::AccountEnv,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CustomAgentField::Name => "Name",
            CustomAgentField::Command => "Command line",
            CustomAgentField::Detect => "Executable to detect (optional)",
            CustomAgentField::Env => "Environment (optional)",
            CustomAgentField::AccountEnv => "Per-account environment (optional)",
        }
    }

    fn placeholder(self) -> &'static str {
        match self {
            CustomAgentField::Name => "Globex Bot",
            CustomAgentField::Command => "globex-bot --tui",
            CustomAgentField::Detect => "Defaults to the first word of the command",
            CustomAgentField::Env => "MODE=fast; REGION=demo",
            CustomAgentField::AccountEnv => "GLOBEX_HOME={account_dir}/globex",
        }
    }

    pub(super) fn hint(self) -> Option<&'static str> {
        match self {
            CustomAgentField::Env => Some(
                "KEY=VALUE pairs separated by ';'. Stored in plain text in settings and session snapshots: don't put secrets here.",
            ),
            CustomAgentField::AccountEnv => Some(
                "KEY=VALUE pairs separated by ';'. {account_dir} is the selected account folder; with any entry the agent is offered once per account.",
            ),
            CustomAgentField::Name | CustomAgentField::Command | CustomAgentField::Detect => None,
        }
    }

    pub fn next(self) -> Self {
        let index = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    pub fn previous(self) -> Self {
        let index = Self::ALL.iter().position(|f| *f == self).unwrap_or(0);
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

pub fn title(draft: &CustomAgentDraft) -> &'static str {
    if draft.id.is_some() {
        "Edit custom agent"
    } else {
        "Add custom agent"
    }
}

pub struct CustomAgentModal {
    editing_id: Option<String>,
    editors: Vec<(CustomAgentField, ViewHandle<EditorView>)>,
    error: Option<String>,
    cancel_button_mouse_state: MouseStateHandle,
    submit_button_mouse_state: MouseStateHandle,
}

#[derive(Debug)]
pub enum CustomAgentModalAction {
    Cancel,
    Submit,
}

pub enum CustomAgentModalEvent {
    Close,
    Submit(CustomAgentDraft),
}

impl CustomAgentModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let font_family = Appearance::as_ref(ctx).ui_font_family();
        let editors = CustomAgentField::ALL
            .into_iter()
            .map(|field| {
                let editor = ctx.add_typed_action_view(move |ctx| {
                    let options = SingleLineEditorOptions {
                        text: TextOptions {
                            font_family_override: Some(font_family),
                            ..Default::default()
                        },
                        propagate_and_no_op_vertical_navigation_keys:
                            PropagateAndNoOpNavigationKeys::Always,
                        ..Default::default()
                    };
                    let mut editor = EditorView::single_line(options, ctx);
                    editor.set_placeholder_text(field.placeholder(), ctx);
                    editor
                });
                ctx.subscribe_to_view(&editor, move |me, _, event, ctx| {
                    me.handle_editor_event(field, event, ctx);
                });
                (field, editor)
            })
            .collect();
        Self {
            editing_id: None,
            editors,
            error: None,
            cancel_button_mouse_state: Default::default(),
            submit_button_mouse_state: Default::default(),
        }
    }

    pub fn on_open(&mut self, draft: CustomAgentDraft, ctx: &mut ViewContext<Self>) {
        self.error = None;
        for (field, editor) in &self.editors {
            let text = field_value(&draft, *field).to_owned();
            editor.update(ctx, |editor, ctx| editor.set_buffer_text(&text, ctx));
        }
        self.editing_id = draft.id;
        self.focus(CustomAgentField::Name, ctx);
        ctx.notify();
    }

    pub fn on_close(&mut self, ctx: &mut ViewContext<Self>) {
        self.error = None;
        self.editing_id = None;
        for (_, editor) in &self.editors {
            editor.update(ctx, |editor, ctx| {
                editor.clear_buffer_and_reset_undo_stack(ctx)
            });
        }
    }

    pub fn set_error(&mut self, error: String, ctx: &mut ViewContext<Self>) {
        self.error = Some(error);
        ctx.notify();
    }

    fn editor(&self, field: CustomAgentField) -> &ViewHandle<EditorView> {
        &self
            .editors
            .iter()
            .find(|(f, _)| *f == field)
            .expect("every field has an editor")
            .1
    }

    fn focus(&self, field: CustomAgentField, ctx: &mut ViewContext<Self>) {
        ctx.focus(self.editor(field));
    }

    fn draft(&self, app: &AppContext) -> CustomAgentDraft {
        let text = |field| self.editor(field).as_ref(app).buffer_text(app);
        CustomAgentDraft {
            id: self.editing_id.clone(),
            name: text(CustomAgentField::Name),
            command: text(CustomAgentField::Command),
            detect: text(CustomAgentField::Detect),
            env: text(CustomAgentField::Env),
            account_env: text(CustomAgentField::AccountEnv),
        }
    }

    fn submit(&mut self, ctx: &mut ViewContext<Self>) {
        let draft = self.draft(ctx);
        if draft.name.trim().is_empty() || draft.command.trim().is_empty() {
            return;
        }
        ctx.emit(CustomAgentModalEvent::Submit(draft));
    }

    fn handle_editor_event(
        &mut self,
        field: CustomAgentField,
        event: &EditorEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            EditorEvent::Navigate(NavigationKey::Tab) => self.focus(field.next(), ctx),
            EditorEvent::Navigate(NavigationKey::ShiftTab) => self.focus(field.previous(), ctx),
            EditorEvent::Enter => self.submit(ctx),
            EditorEvent::Escape => ctx.emit(CustomAgentModalEvent::Close),
            EditorEvent::Edited(_) => {
                self.error = None;
                ctx.notify();
            }
            _ => {}
        }
    }
}

fn field_value(draft: &CustomAgentDraft, field: CustomAgentField) -> &str {
    match field {
        CustomAgentField::Name => &draft.name,
        CustomAgentField::Command => &draft.command,
        CustomAgentField::Detect => &draft.detect,
        CustomAgentField::Env => &draft.env,
        CustomAgentField::AccountEnv => &draft.account_env,
    }
}

impl Entity for CustomAgentModal {
    type Event = CustomAgentModalEvent;
}

impl View for CustomAgentModal {
    fn ui_name() -> &'static str {
        "CustomAgentModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let draft = self.draft(app);
        let enabled = !draft.name.trim().is_empty() && !draft.command.trim().is_empty();

        let mut column = Flex::column();
        for (field, editor) in &self.editors {
            column.add_child(
                Container::new(
                    Text::new(field.label(), appearance.ui_font_family(), LABEL_FONT_SIZE)
                        .with_color(theme.active_ui_text_color().into())
                        .finish(),
                )
                .with_margin_bottom(4.)
                .finish(),
            );
            let editor = Container::new(ChildView::new(editor).finish());
            match field.hint() {
                Some(hint) => {
                    column.add_child(editor.with_margin_bottom(4.).finish());
                    column.add_child(
                        Container::new(
                            Text::new(hint, appearance.ui_font_family(), LABEL_FONT_SIZE)
                                .with_color(theme.sub_text_color(theme.background()).into())
                                .finish(),
                        )
                        .with_margin_bottom(12.)
                        .finish(),
                    );
                }
                None => column.add_child(editor.with_margin_bottom(12.).finish()),
            }
        }

        let button_style = UiComponentStyles {
            font_size: Some(14.),
            padding: Some(Coords::uniform(8.).left(12.).right(12.)),
            ..Default::default()
        };
        let mut submit = appearance
            .ui_builder()
            .button(
                ButtonVariant::Accent,
                self.submit_button_mouse_state.clone(),
            )
            .with_text_label("Save".to_owned())
            .with_style(button_style);
        if !enabled {
            submit = submit.disabled();
        }
        let status: Box<dyn Element> = match &self.error {
            Some(error) => Text::new(error.clone(), appearance.ui_font_family(), LABEL_FONT_SIZE)
                .with_color(theme.ui_error_color())
                .finish(),
            None => Empty::new().finish(),
        };
        column.add_child(
            Flex::row()
                .with_main_axis_size(MainAxisSize::Max)
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(Expanded::new(1., status).finish())
                .with_child(
                    appearance
                        .ui_builder()
                        .button(
                            ButtonVariant::Secondary,
                            self.cancel_button_mouse_state.clone(),
                        )
                        .with_text_label("Cancel".to_owned())
                        .with_style(button_style)
                        .build()
                        .on_click(|ctx, _, _| {
                            ctx.dispatch_typed_action(CustomAgentModalAction::Cancel);
                        })
                        .finish(),
                )
                .with_child(
                    Container::new(
                        submit
                            .build()
                            .on_click(|ctx, _, _| {
                                ctx.dispatch_typed_action(CustomAgentModalAction::Submit);
                            })
                            .finish(),
                    )
                    .with_margin_left(12.)
                    .finish(),
                )
                .finish(),
        );
        column.finish()
    }
}

impl TypedActionView for CustomAgentModal {
    type Action = CustomAgentModalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            CustomAgentModalAction::Cancel => ctx.emit(CustomAgentModalEvent::Close),
            CustomAgentModalAction::Submit => self.submit(ctx),
        }
    }
}

#[cfg(test)]
#[path = "custom_agent_modal_tests.rs"]
mod tests;
