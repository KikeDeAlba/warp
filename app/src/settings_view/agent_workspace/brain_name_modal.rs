//! Inline form to create or rename a gaze brain, shown at the top of the Brains page.

use warpui::elements::{
    Border, Container, CornerRadius, CrossAxisAlignment, Element, Flex, MouseStateHandle,
    ParentElement, Radius, Text,
};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{UiComponent, UiComponentStyles};
use warpui::{AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle};

use super::brains_page::render_button;
use crate::agent_workspace::brains::sharing::{Sharing, SharingSnapshot};
use crate::agent_workspace::ids::BrainName;
use crate::appearance::Appearance;
use crate::editor::{EditorView, Event as EditorEvent, SingleLineEditorOptions, TextOptions};
use crate::settings_view::editor_text_colors;
use crate::settings_view::settings_page::CONTENT_FONT_SIZE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainNameMode {
    Create,
    Rename { from: BrainName },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainNameModalEvent {
    Submit {
        mode: BrainNameMode,
        name: BrainName,
        title: Option<String>,
        share: bool,
    },
    Cancel,
}

#[derive(Clone, Debug)]
pub enum BrainNameModalAction {
    Submit,
    ToggleConsent,
    Cancel,
}

pub fn rename_sharing(mode: &BrainNameMode, sharing: &SharingSnapshot, name: &str) -> Sharing {
    match mode {
        BrainNameMode::Create => Sharing::Private,
        BrainNameMode::Rename { from } if from.as_str() == name => Sharing::Private,
        BrainNameMode::Rename { .. } => sharing.sharing(name),
    }
}

pub struct BrainNameModal {
    mode: BrainNameMode,
    name_editor: ViewHandle<EditorView>,
    title_editor: ViewHandle<EditorView>,
    error: Option<String>,
    sharing: SharingSnapshot,
    consented: bool,
    consent_checkbox: MouseStateHandle,
    submit_button: MouseStateHandle,
    cancel_button: MouseStateHandle,
}

impl BrainNameModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let name_editor = Self::create_editor("Name (lowercase, e.g. acme)", ctx);
        let title_editor = Self::create_editor("Title (optional, e.g. Acme)", ctx);
        for editor in [&name_editor, &title_editor] {
            ctx.subscribe_to_view(editor, |me, _, event, ctx| match event {
                EditorEvent::Enter => me.submit(ctx),
                EditorEvent::Escape => ctx.emit(BrainNameModalEvent::Cancel),
                EditorEvent::Edited(_) => {
                    me.consented = false;
                    ctx.notify();
                }
                _ => {}
            });
        }
        Self {
            mode: BrainNameMode::Create,
            name_editor,
            title_editor,
            error: None,
            sharing: SharingSnapshot::default(),
            consented: false,
            consent_checkbox: MouseStateHandle::default(),
            submit_button: MouseStateHandle::default(),
            cancel_button: MouseStateHandle::default(),
        }
    }

    fn create_editor(
        placeholder: &'static str,
        ctx: &mut ViewContext<Self>,
    ) -> ViewHandle<EditorView> {
        ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let options = SingleLineEditorOptions {
                text: TextOptions {
                    font_size_override: Some(appearance.ui_font_size()),
                    font_family_override: Some(appearance.ui_font_family()),
                    text_colors_override: Some(editor_text_colors(appearance)),
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut editor = EditorView::single_line(options, ctx);
            editor.set_placeholder_text(placeholder, ctx);
            editor
        })
    }

    /// Resets the form for `mode` and focuses the name field.
    pub fn open(
        &mut self,
        mode: BrainNameMode,
        sharing: SharingSnapshot,
        ctx: &mut ViewContext<Self>,
    ) {
        let name = match &mode {
            BrainNameMode::Create => String::new(),
            BrainNameMode::Rename { from } => from.to_string(),
        };
        self.mode = mode;
        self.error = None;
        self.sharing = sharing;
        self.consented = false;
        self.name_editor
            .update(ctx, |editor, ctx| editor.set_buffer_text(&name, ctx));
        self.title_editor
            .update(ctx, |editor, ctx| editor.set_buffer_text("", ctx));
        ctx.focus(&self.name_editor);
        ctx.notify();
    }

    fn submit(&mut self, ctx: &mut ViewContext<Self>) {
        let name = self.name_editor.as_ref(ctx).buffer_text(ctx);
        let name = match BrainName::new(name.trim()) {
            Ok(name) => name,
            Err(err) => {
                self.error = Some(err.to_string());
                ctx.notify();
                return;
            }
        };
        if let BrainNameMode::Rename { from } = &self.mode
            && from == &name
        {
            ctx.emit(BrainNameModalEvent::Cancel);
            return;
        }
        let sharing = rename_sharing(&self.mode, &self.sharing, name.as_str());
        if !sharing.allows(self.consented) {
            self.error = Some(format!(
                "Tick the box to confirm: {}",
                sharing.consent_checkbox_label()
            ));
            ctx.notify();
            return;
        }
        let title = match self.mode {
            BrainNameMode::Create => {
                let title = self.title_editor.as_ref(ctx).buffer_text(ctx);
                let title = title.trim();
                (!title.is_empty()).then(|| title.to_owned())
            }
            BrainNameMode::Rename { .. } => None,
        };
        self.error = None;
        ctx.emit(BrainNameModalEvent::Submit {
            mode: self.mode.clone(),
            name,
            title,
            share: sharing.share_flag(self.consented),
        });
    }
}

fn render_input(appearance: &Appearance, editor: &ViewHandle<EditorView>) -> Box<dyn Element> {
    appearance
        .ui_builder()
        .text_input(editor.clone())
        .with_style(UiComponentStyles {
            background: Some(appearance.theme().surface_2().into()),
            ..Default::default()
        })
        .build()
        .finish()
}

impl Entity for BrainNameModal {
    type Event = BrainNameModalEvent;
}

impl TypedActionView for BrainNameModal {
    type Action = BrainNameModalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainNameModalAction::Submit => self.submit(ctx),
            BrainNameModalAction::ToggleConsent => {
                self.consented = !self.consented;
                ctx.notify();
            }
            BrainNameModalAction::Cancel => ctx.emit(BrainNameModalEvent::Cancel),
        }
    }
}

impl View for BrainNameModal {
    fn ui_name() -> &'static str {
        "BrainNameModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let (heading, submit_label) = match &self.mode {
            BrainNameMode::Create => ("Create brain".to_owned(), "Create"),
            BrainNameMode::Rename { from } => (format!("Rename {from}"), "Rename"),
        };

        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(8.)
            .with_child(
                Text::new(heading, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                    .with_color(theme.active_ui_text_color().into())
                    .finish(),
            )
            .with_child(render_input(appearance, &self.name_editor));
        if self.mode == BrainNameMode::Create {
            column.add_child(render_input(appearance, &self.title_editor));
        }
        let typed = self.name_editor.as_ref(app).buffer_text(app);
        let typed = typed.trim();
        let sharing = rename_sharing(&self.mode, &self.sharing, typed);
        if !typed.is_empty()
            && let Some(message) = sharing.consent_message(typed)
        {
            column.add_child(
                Text::new(message, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                    .with_color(theme.active_ui_text_color().into())
                    .finish(),
            );
            column.add_child(
                appearance
                    .ui_builder()
                    .checkbox(self.consent_checkbox.clone(), Some(12.))
                    .with_label(
                        appearance
                            .ui_builder()
                            .span(sharing.consent_checkbox_label()),
                    )
                    .check(self.consented)
                    .build()
                    .on_click(|ctx, _, _| {
                        ctx.dispatch_typed_action(BrainNameModalAction::ToggleConsent)
                    })
                    .finish(),
            );
        }
        if let Some(error) = &self.error {
            column.add_child(
                Text::new(
                    error.clone(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(theme.ui_error_color())
                .finish(),
            );
        }
        column.add_child(
            Flex::row()
                .with_spacing(8.)
                .with_child(render_button(
                    appearance,
                    submit_label,
                    ButtonVariant::Accent,
                    self.submit_button.clone(),
                    Some(BrainNameModalAction::Submit),
                ))
                .with_child(render_button(
                    appearance,
                    "Cancel",
                    ButtonVariant::Secondary,
                    self.cancel_button.clone(),
                    Some(BrainNameModalAction::Cancel),
                ))
                .finish(),
        );

        Container::new(column.finish())
            .with_uniform_padding(12.)
            .with_margin_bottom(12.)
            .with_border(Border::all(1.).with_border_fill(theme.outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .finish()
    }
}

#[cfg(test)]
#[path = "brain_name_modal_tests.rs"]
mod tests;
