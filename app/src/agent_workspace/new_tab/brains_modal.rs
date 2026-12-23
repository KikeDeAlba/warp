use std::path::PathBuf;
use std::time::Duration;

use warp_completer::completer::{
    self as completer, CompleterOptions, CompletionsFallbackStrategy, EngineFileType, MatchStrategy,
};
use warp_editor::editor::NavigationKey;
use warpui::r#async::Timer;
use warpui::elements::{
    ChildView, Container, CrossAxisAlignment, Element, Flex, Hoverable, MouseStateHandle,
    ParentElement, Text,
};
use warpui::keymap::FixedBinding;
use warpui::keymap::macros::*;
use warpui::platform::Cursor;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{UiComponent as _, UiComponentStyles};
use warpui::{
    AppContext, Entity, FocusContext, SingletonEntity as _, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::LaunchSpec;
use super::directory::{
    self, DirectoryError, DirectorySuggestion, completion_line, directory_suggestions,
    display_directory, resolve_directory,
};
use crate::agent_workspace::brains::picker::{
    BrainsPicker, BrainsPickerEvent, BrainsPickerOptions,
};
use crate::agent_workspace::ids::BrainName;
use crate::appearance::Appearance;
use crate::completer::SessionContext;
use crate::editor::{
    EditOrigin, EditorView, Event as EditorEvent, PropagateAndNoOpNavigationKeys,
    SingleLineEditorOptions, TextOptions,
};

pub const OPEN_LABEL: &str = "Open";
pub const CANCEL_LABEL: &str = "Cancel";
pub const BRAINS_HEADING: &str = "Brains for this tab";
pub const DIRECTORY_HEADING: &str = "Directory";
pub const DIRECTORY_PLACEHOLDER: &str = "~/projects/acme";

const MODAL_CONTEXT: &str = "AgentWorkspaceBrainsLaunchModal";

pub fn init(app: &mut AppContext) {
    app.register_fixed_bindings(vec![
        FixedBinding::new("escape", BrainsLaunchAction::Cancel, id!(MODAL_CONTEXT)),
        FixedBinding::new("enter", BrainsLaunchAction::Launch, id!(MODAL_CONTEXT)),
    ]);
}

#[derive(Clone)]
pub struct LaunchRequest {
    pub spec: LaunchSpec,
    pub defaults: Vec<BrainName>,
    pub offers_brains: bool,
    pub ask_directory: bool,
    pub directory: Option<PathBuf>,
    pub completion: Option<SessionContext>,
}

pub fn launch_spec(
    spec: &LaunchSpec,
    brains: Option<&[BrainName]>,
    cwd: Option<PathBuf>,
) -> LaunchSpec {
    LaunchSpec {
        brains: brains
            .map(<[BrainName]>::to_vec)
            .or_else(|| spec.brains.clone()),
        cwd: cwd.or_else(|| spec.cwd.clone()),
        ..spec.clone()
    }
}

pub const SUGGESTION_DEBOUNCE: Duration = Duration::from_millis(150);

pub fn next_suggestion(current: Option<usize>, len: usize, forward: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    match (current, forward) {
        (None, true) => Some(0),
        (None, false) => Some(len - 1),
        (Some(index), true) => Some((index + 1) % len),
        (Some(0), false) => None,
        (Some(index), false) => Some(index.min(len) - 1),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsLaunchEvent {
    Launch(LaunchSpec),
    Cancel,
}

#[derive(Clone, Debug)]
pub enum BrainsLaunchAction {
    Launch,
    Cancel,
    AcceptSuggestion(usize),
}

struct ActiveRequest {
    spec: LaunchSpec,
    offers_brains: bool,
    ask_directory: bool,
    base: Option<PathBuf>,
    completion: Option<SessionContext>,
}

pub struct BrainsLaunchModal {
    request: Option<ActiveRequest>,
    picker: ViewHandle<BrainsPicker>,
    directory: ViewHandle<EditorView>,
    directory_error: Option<DirectoryError>,
    suggestions: Vec<DirectorySuggestion>,
    suggestion_rows: Vec<MouseStateHandle>,
    selected_suggestion: Option<usize>,
    completion_generation: u64,
    launch_button: MouseStateHandle,
    cancel_button: MouseStateHandle,
}

impl BrainsLaunchModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let picker = ctx.add_typed_action_view(|ctx| {
            BrainsPicker::new(BrainsPickerOptions::launch_modal(), ctx)
        });
        ctx.subscribe_to_view(&picker, |me, _, event, ctx| {
            me.handle_picker_event(event, ctx);
        });
        let directory = ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let mut editor = EditorView::single_line(
                SingleLineEditorOptions {
                    text: TextOptions::ui_text(Some(appearance.ui_font_size()), appearance),
                    propagate_and_no_op_vertical_navigation_keys:
                        PropagateAndNoOpNavigationKeys::Always,
                    ..Default::default()
                },
                ctx,
            );
            editor.set_placeholder_text(DIRECTORY_PLACEHOLDER, ctx);
            editor
        });
        ctx.subscribe_to_view(&directory, |me, _, event, ctx| {
            me.handle_directory_event(event, ctx);
        });
        Self {
            request: None,
            picker,
            directory,
            directory_error: None,
            suggestions: Vec::new(),
            suggestion_rows: Vec::new(),
            selected_suggestion: None,
            completion_generation: 0,
            launch_button: MouseStateHandle::default(),
            cancel_button: MouseStateHandle::default(),
        }
    }

    pub fn open(&mut self, request: LaunchRequest, ctx: &mut ViewContext<Self>) {
        let home = dirs::home_dir();
        let base = directory::initial_directory(request.directory.clone(), home.clone());
        let initial_text = base
            .as_deref()
            .map(|path| display_directory(path, home.as_deref()))
            .unwrap_or_default();
        self.directory.update(ctx, |editor, ctx| {
            editor.set_buffer_text(&initial_text, ctx)
        });
        self.picker
            .update(ctx, |picker, ctx| picker.open(&request.defaults, ctx));
        self.request = Some(ActiveRequest {
            spec: request.spec,
            offers_brains: request.offers_brains,
            ask_directory: request.ask_directory,
            base,
            completion: request.completion,
        });
        self.directory_error = None;
        self.clear_suggestions();
        if request.offers_brains {
            self.picker
                .update(ctx, |picker, ctx| picker.focus_search(ctx));
        } else if request.ask_directory {
            ctx.focus(&self.directory);
        } else {
            ctx.focus_self();
        }
        ctx.notify();
    }

    fn clear_suggestions(&mut self) {
        self.completion_generation += 1;
        self.suggestions.clear();
        self.suggestion_rows.clear();
        self.selected_suggestion = None;
    }

    fn directory_text(&self, ctx: &AppContext) -> String {
        self.directory.as_ref(ctx).buffer_text(ctx)
    }

    fn resolve(&self, ctx: &AppContext) -> Result<PathBuf, DirectoryError> {
        let base = self
            .request
            .as_ref()
            .and_then(|request| request.base.clone());
        resolve_directory(
            &self.directory_text(ctx),
            dirs::home_dir().as_deref(),
            base.as_deref(),
        )
    }

    fn handle_picker_event(&mut self, event: &BrainsPickerEvent, ctx: &mut ViewContext<Self>) {
        match event {
            BrainsPickerEvent::Submit => self.launch(ctx),
            BrainsPickerEvent::Close => self.cancel(ctx),
            BrainsPickerEvent::Changed(_) | BrainsPickerEvent::Manage => {}
        }
    }

    fn handle_directory_event(&mut self, event: &EditorEvent, ctx: &mut ViewContext<Self>) {
        match event {
            EditorEvent::Edited(EditOrigin::UserTyped | EditOrigin::UserInitiated) => {
                self.directory_error = None;
                self.request_suggestions(ctx);
                ctx.notify();
            }
            EditorEvent::Navigate(NavigationKey::Down) => {
                self.selected_suggestion =
                    next_suggestion(self.selected_suggestion, self.suggestions.len(), true);
                ctx.notify();
            }
            EditorEvent::Navigate(NavigationKey::Up) => {
                self.selected_suggestion =
                    next_suggestion(self.selected_suggestion, self.suggestions.len(), false);
                ctx.notify();
            }
            EditorEvent::Navigate(NavigationKey::Tab) => {
                if self.suggestions.is_empty() {
                    self.focus_after_directory(ctx);
                } else {
                    let index = self.selected_suggestion.unwrap_or(0);
                    self.accept_suggestion(index, ctx);
                }
            }
            EditorEvent::Enter => match self.selected_suggestion {
                Some(index) => self.accept_suggestion(index, ctx),
                None => self.launch(ctx),
            },
            EditorEvent::Escape => {
                if self.suggestions.is_empty() {
                    self.cancel(ctx);
                } else {
                    self.clear_suggestions();
                    ctx.notify();
                }
            }
            _ => {}
        }
    }

    fn accept_suggestion(&mut self, index: usize, ctx: &mut ViewContext<Self>) {
        let Some(suggestion) = self.suggestions.get(index).cloned() else {
            return;
        };
        self.directory.update(ctx, |editor, ctx| {
            editor.set_buffer_text(&suggestion.value, ctx)
        });
        self.directory_error = None;
        self.request_suggestions(ctx);
        ctx.focus(&self.directory);
        ctx.notify();
    }

    fn focus_after_directory(&mut self, ctx: &mut ViewContext<Self>) {
        if self
            .request
            .as_ref()
            .is_some_and(|request| request.offers_brains)
        {
            self.picker
                .update(ctx, |picker, ctx| picker.focus_search(ctx));
        } else {
            ctx.focus_self();
        }
        ctx.notify();
    }

    fn request_suggestions(&mut self, ctx: &mut ViewContext<Self>) {
        self.clear_suggestions();
        let generation = self.completion_generation;
        ctx.spawn(Timer::after(SUGGESTION_DEBOUNCE), move |me, _, ctx| {
            if me.completion_generation == generation {
                me.fetch_suggestions(ctx);
            }
        });
    }

    fn fetch_suggestions(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(context) = self
            .request
            .as_ref()
            .and_then(|request| request.completion.clone())
        else {
            return;
        };
        let input = self.directory_text(ctx);
        if input.trim().is_empty() {
            return;
        }
        let generation = self.completion_generation;
        let line = completion_line(&input);
        ctx.spawn(
            async move {
                let options = CompleterOptions {
                    match_strategy: MatchStrategy::CaseInsensitive,
                    fallback_strategy: CompletionsFallbackStrategy::FilePaths,
                    suggest_file_path_completions_only: true,
                    parse_quotes_as_literals: false,
                };
                let results =
                    completer::suggestions(&line, line.len(), None, options, &context).await?;
                let start = results.replacement_span.start();
                let end = results.replacement_span.end();
                let candidates: Vec<(String, String, bool)> = results
                    .suggestions
                    .into_iter()
                    .map(|matched| {
                        let suggestion = matched.suggestion;
                        (
                            suggestion.display.to_string(),
                            suggestion.replacement.to_string(),
                            suggestion.file_type == Some(EngineFileType::Directory),
                        )
                    })
                    .collect();
                Some((input, start, end, candidates))
            },
            move |me, result, ctx| {
                if me.completion_generation != generation {
                    return;
                }
                let Some((input, start, end, candidates)) = result else {
                    return;
                };
                me.suggestions = directory_suggestions(
                    &input,
                    start,
                    end,
                    candidates.iter().map(|(display, value, is_dir)| {
                        (display.as_str(), value.as_str(), *is_dir)
                    }),
                );
                me.suggestion_rows = me
                    .suggestions
                    .iter()
                    .map(|_| MouseStateHandle::default())
                    .collect();
                ctx.notify();
            },
        );
    }

    fn launch(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(request) = self.request.as_ref() else {
            return;
        };
        let cwd = if request.ask_directory {
            match self.resolve(ctx) {
                Ok(path) => Some(path),
                Err(error) => {
                    self.directory_error = Some(error);
                    ctx.focus(&self.directory);
                    ctx.notify();
                    return;
                }
            }
        } else {
            None
        };
        let selected = request
            .offers_brains
            .then(|| self.picker.as_ref(ctx).selected().to_vec());
        let spec = launch_spec(&request.spec, selected.as_deref(), cwd);
        self.request = None;
        self.clear_suggestions();
        ctx.emit(BrainsLaunchEvent::Launch(spec));
    }

    fn cancel(&mut self, ctx: &mut ViewContext<Self>) {
        self.request = None;
        self.clear_suggestions();
        ctx.emit(BrainsLaunchEvent::Cancel);
    }

    fn render_directory(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let font = appearance.ui_font_family();
        let font_size = appearance.ui_builder().ui_font_size();
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(6.)
            .with_child(
                Text::new(DIRECTORY_HEADING.to_owned(), font, font_size)
                    .with_color(theme.active_ui_text_color().into())
                    .finish(),
            )
            .with_child(
                appearance
                    .ui_builder()
                    .text_input(self.directory.clone())
                    .with_style(UiComponentStyles {
                        background: Some(theme.surface_2().into()),
                        ..Default::default()
                    })
                    .build()
                    .finish(),
            );
        for (index, (suggestion, state)) in self
            .suggestions
            .iter()
            .zip(self.suggestion_rows.iter())
            .enumerate()
        {
            let selected = self.selected_suggestion == Some(index);
            let label = suggestion.display.clone();
            let text_color = theme.active_ui_text_color();
            let selected_fill = theme.surface_2();
            let row = Hoverable::new(state.clone(), move |hover| {
                let mut container = Container::new(
                    Text::new_inline(label.clone(), font, font_size)
                        .with_color(text_color.into())
                        .finish(),
                )
                .with_horizontal_padding(8.)
                .with_vertical_padding(3.);
                if selected || hover.is_hovered() {
                    container = container.with_background(selected_fill);
                }
                container.finish()
            })
            .with_cursor(Cursor::PointingHand)
            .on_click(move |ctx, _, _| {
                ctx.dispatch_typed_action(BrainsLaunchAction::AcceptSuggestion(index))
            })
            .finish();
            column.add_child(row);
        }
        if let Some(error) = self.directory_error {
            column.add_child(
                Text::new(error.message().to_owned(), font, font_size - 1.)
                    .with_color(theme.ui_error_color())
                    .finish(),
            );
        }
        column.finish()
    }
}

impl Entity for BrainsLaunchModal {
    type Event = BrainsLaunchEvent;
}

impl TypedActionView for BrainsLaunchModal {
    type Action = BrainsLaunchAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainsLaunchAction::Launch => self.launch(ctx),
            BrainsLaunchAction::Cancel => self.cancel(ctx),
            BrainsLaunchAction::AcceptSuggestion(index) => self.accept_suggestion(*index, ctx),
        }
    }
}

fn button(
    appearance: &Appearance,
    label: &str,
    variant: ButtonVariant,
    mouse_state: MouseStateHandle,
    action: BrainsLaunchAction,
) -> Box<dyn Element> {
    appearance
        .ui_builder()
        .button(variant, mouse_state)
        .with_centered_text_label(label.to_owned())
        .build()
        .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
        .finish()
}

impl View for BrainsLaunchModal {
    fn ui_name() -> &'static str {
        MODAL_CONTEXT
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if !focus_ctx.is_self_focused() {
            return;
        }
        match self.request.as_ref() {
            Some(request) if request.offers_brains => {
                self.picker
                    .update(ctx, |picker, ctx| picker.focus_search(ctx));
            }
            Some(request) if request.ask_directory => ctx.focus(&self.directory),
            _ => {}
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let font_size = appearance.ui_builder().ui_font_size();
        let (offers_brains, ask_directory) =
            self.request.as_ref().map_or((false, false), |request| {
                (request.offers_brains, request.ask_directory)
            });

        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(12.);
        if offers_brains {
            column.add_child(
                Text::new(
                    BRAINS_HEADING.to_owned(),
                    appearance.ui_font_family(),
                    font_size,
                )
                .with_color(theme.active_ui_text_color().into())
                .finish(),
            );
            column.add_child(ChildView::new(&self.picker).finish());
        }
        if ask_directory {
            column.add_child(self.render_directory(appearance));
        }
        column.add_child(
            Flex::row()
                .with_spacing(8.)
                .with_child(button(
                    appearance,
                    OPEN_LABEL,
                    ButtonVariant::Accent,
                    self.launch_button.clone(),
                    BrainsLaunchAction::Launch,
                ))
                .with_child(button(
                    appearance,
                    CANCEL_LABEL,
                    ButtonVariant::Secondary,
                    self.cancel_button.clone(),
                    BrainsLaunchAction::Cancel,
                ))
                .finish(),
        );

        Container::new(column.finish())
            .with_uniform_padding(16.)
            .finish()
    }
}

#[cfg(test)]
#[path = "brains_modal_tests.rs"]
mod tests;
