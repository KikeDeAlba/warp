use std::path::PathBuf;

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

use crate::agent_workspace::ids::{AccountName, is_valid_name};
use crate::appearance::Appearance;
use crate::editor::{
    EditorView, Event as EditorEvent, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions,
    TextOptions,
};

const LABEL_FONT_SIZE: f32 = 12.;
const NAME_HINT: &str = "Lowercase letters, digits, '.', '_' or '-' (up to 64).";
const RENAME_WARNING: &str = "The folder is moved. Claude keeps its login in the system keychain under the folder path, so run /login in Claude again after renaming.";
const IMPORT_WARNING: &str = "The folder is moved into the accounts folder, so anything that used its old path stops finding it. Claude needs /login again after the move.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountNameModalMode {
    Create,
    Rename { from: AccountName },
    Import,
}

impl AccountNameModalMode {
    pub fn title(&self) -> String {
        match self {
            AccountNameModalMode::Create => "Add account".to_owned(),
            AccountNameModalMode::Rename { from } => format!("Rename account {from}"),
            AccountNameModalMode::Import => "Import account folder".to_owned(),
        }
    }

    pub fn submit_label(&self) -> &'static str {
        match self {
            AccountNameModalMode::Create => "Add",
            AccountNameModalMode::Rename { .. } => "Rename",
            AccountNameModalMode::Import => "Import",
        }
    }

    pub fn warning(&self) -> Option<&'static str> {
        match self {
            AccountNameModalMode::Create => None,
            AccountNameModalMode::Rename { .. } => Some(RENAME_WARNING),
            AccountNameModalMode::Import => Some(IMPORT_WARNING),
        }
    }

    fn needs_path(&self) -> bool {
        matches!(self, AccountNameModalMode::Import)
    }
}

pub fn expand_home(path: &str) -> PathBuf {
    let path = path.trim();
    match (path.strip_prefix("~/"), dirs::home_dir()) {
        (Some(rest), Some(home)) => home.join(rest),
        _ if path == "~" => dirs::home_dir().unwrap_or_else(|| PathBuf::from(path)),
        _ => PathBuf::from(path),
    }
}

pub fn can_submit(mode: &AccountNameModalMode, name: &str, path: &str) -> bool {
    let name = name.trim();
    if !is_valid_name(name) {
        return false;
    }
    match mode {
        AccountNameModalMode::Create => true,
        AccountNameModalMode::Rename { from } => from.as_str() != name,
        AccountNameModalMode::Import => !path.trim().is_empty(),
    }
}

pub struct AccountNameModal {
    mode: AccountNameModalMode,
    name_editor: ViewHandle<EditorView>,
    path_editor: ViewHandle<EditorView>,
    error: Option<String>,
    cancel_button_mouse_state: MouseStateHandle,
    submit_button_mouse_state: MouseStateHandle,
}

#[derive(Debug)]
pub enum AccountNameModalAction {
    Cancel,
    Submit,
}

pub enum AccountNameModalEvent {
    Close,
    Submit {
        mode: AccountNameModalMode,
        name: String,
        path: Option<PathBuf>,
    },
}

impl AccountNameModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let name_editor = single_line_editor("acme", ctx);
        let path_editor = single_line_editor("~/.claude-acme", ctx);
        ctx.subscribe_to_view(&name_editor, |me, _, event, ctx| {
            me.handle_editor_event(event, ctx);
        });
        ctx.subscribe_to_view(&path_editor, |me, _, event, ctx| {
            me.handle_editor_event(event, ctx);
        });
        Self {
            mode: AccountNameModalMode::Create,
            name_editor,
            path_editor,
            error: None,
            cancel_button_mouse_state: Default::default(),
            submit_button_mouse_state: Default::default(),
        }
    }

    pub fn mode(&self) -> &AccountNameModalMode {
        &self.mode
    }

    pub fn on_open(&mut self, mode: AccountNameModalMode, ctx: &mut ViewContext<Self>) {
        let initial_name = match &mode {
            AccountNameModalMode::Rename { from } => from.to_string(),
            AccountNameModalMode::Create | AccountNameModalMode::Import => String::new(),
        };
        self.mode = mode;
        self.error = None;
        self.name_editor.update(ctx, |editor, ctx| {
            editor.set_buffer_text(&initial_name, ctx);
        });
        self.path_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
        if self.mode.needs_path() {
            ctx.focus(&self.path_editor);
        } else {
            ctx.focus(&self.name_editor);
        }
        ctx.notify();
    }

    pub fn on_close(&mut self, ctx: &mut ViewContext<Self>) {
        self.error = None;
        self.name_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
        self.path_editor.update(ctx, |editor, ctx| {
            editor.clear_buffer_and_reset_undo_stack(ctx);
        });
    }

    pub fn set_error(&mut self, error: String, ctx: &mut ViewContext<Self>) {
        self.error = Some(error);
        ctx.notify();
    }

    fn texts(&self, app: &AppContext) -> (String, String) {
        (
            self.name_editor.as_ref(app).buffer_text(app),
            self.path_editor.as_ref(app).buffer_text(app),
        )
    }

    fn submit(&mut self, ctx: &mut ViewContext<Self>) {
        let (name, path) = self.texts(ctx);
        if !can_submit(&self.mode, &name, &path) {
            return;
        }
        let path = self.mode.needs_path().then(|| expand_home(&path));
        ctx.emit(AccountNameModalEvent::Submit {
            mode: self.mode.clone(),
            name: name.trim().to_owned(),
            path,
        });
    }

    fn handle_editor_event(&mut self, event: &EditorEvent, ctx: &mut ViewContext<Self>) {
        match event {
            EditorEvent::Navigate(NavigationKey::Tab | NavigationKey::ShiftTab)
                if self.mode.needs_path() =>
            {
                if self.name_editor.is_focused(ctx) {
                    ctx.focus(&self.path_editor);
                } else {
                    ctx.focus(&self.name_editor);
                }
            }
            EditorEvent::Enter => self.submit(ctx),
            EditorEvent::Escape => ctx.emit(AccountNameModalEvent::Close),
            EditorEvent::Edited(_) => {
                self.error = None;
                ctx.notify();
            }
            _ => {}
        }
    }
}

fn single_line_editor(
    placeholder: &str,
    ctx: &mut ViewContext<AccountNameModal>,
) -> ViewHandle<EditorView> {
    let font_family = Appearance::as_ref(ctx).ui_font_family();
    let placeholder = placeholder.to_owned();
    ctx.add_typed_action_view(move |ctx| {
        let options = SingleLineEditorOptions {
            text: TextOptions {
                font_family_override: Some(font_family),
                ..Default::default()
            },
            propagate_and_no_op_vertical_navigation_keys: PropagateAndNoOpNavigationKeys::Always,
            ..Default::default()
        };
        let mut editor = EditorView::single_line(options, ctx);
        editor.set_placeholder_text(placeholder, ctx);
        editor
    })
}

fn label(text: &str, appearance: &Appearance) -> Box<dyn Element> {
    Container::new(
        Text::new(
            text.to_owned(),
            appearance.ui_font_family(),
            LABEL_FONT_SIZE,
        )
        .with_color(appearance.theme().active_ui_text_color().into())
        .finish(),
    )
    .with_margin_bottom(4.)
    .finish()
}

fn note(text: &str, appearance: &Appearance) -> Box<dyn Element> {
    let theme = appearance.theme();
    Text::new(
        text.to_owned(),
        appearance.ui_font_family(),
        LABEL_FONT_SIZE,
    )
    .with_color(theme.sub_text_color(theme.background()).into())
    .finish()
}

impl Entity for AccountNameModal {
    type Event = AccountNameModalEvent;
}

impl View for AccountNameModal {
    fn ui_name() -> &'static str {
        "AccountNameModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let (name, path) = self.texts(app);
        let enabled = can_submit(&self.mode, &name, &path);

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
            .with_text_label(self.mode.submit_label().to_owned())
            .with_style(button_style);
        if !enabled {
            submit = submit.disabled();
        }

        let status: Box<dyn Element> = match &self.error {
            Some(error) => Text::new(error.clone(), appearance.ui_font_family(), LABEL_FONT_SIZE)
                .with_color(appearance.theme().ui_error_color())
                .finish(),
            None => Empty::new().finish(),
        };

        let buttons = Flex::row()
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
                        ctx.dispatch_typed_action(AccountNameModalAction::Cancel);
                    })
                    .finish(),
            )
            .with_child(
                Container::new(
                    submit
                        .build()
                        .on_click(|ctx, _, _| {
                            ctx.dispatch_typed_action(AccountNameModalAction::Submit);
                        })
                        .finish(),
                )
                .with_margin_left(12.)
                .finish(),
            )
            .finish();

        let mut column = Flex::column();
        if self.mode.needs_path() {
            column.add_child(label("Folder to import", appearance));
            column.add_child(
                Container::new(ChildView::new(&self.path_editor).finish())
                    .with_margin_bottom(4.)
                    .finish(),
            );
            column.add_child(
                Container::new(note(
                    "An account folder (with claude/ or codex/), a Claude config folder or a Codex home.",
                    appearance,
                ))
                .with_margin_bottom(16.)
                .finish(),
            );
        }
        column.add_child(label("Account name", appearance));
        column.add_child(
            Container::new(ChildView::new(&self.name_editor).finish())
                .with_margin_bottom(4.)
                .finish(),
        );
        column.add_child(
            Container::new(note(NAME_HINT, appearance))
                .with_margin_bottom(16.)
                .finish(),
        );
        if let Some(warning) = self.mode.warning() {
            column.add_child(
                Container::new(
                    Text::new(
                        warning.to_owned(),
                        appearance.ui_font_family(),
                        LABEL_FONT_SIZE,
                    )
                    .with_color(appearance.theme().active_ui_text_color().into())
                    .finish(),
                )
                .with_margin_bottom(16.)
                .finish(),
            );
        }
        column.add_child(buttons);
        column.finish()
    }
}

impl TypedActionView for AccountNameModal {
    type Action = AccountNameModalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AccountNameModalAction::Cancel => ctx.emit(AccountNameModalEvent::Close),
            AccountNameModalAction::Submit => self.submit(ctx),
        }
    }
}

#[cfg(test)]
#[path = "account_name_modal_tests.rs"]
mod tests;
