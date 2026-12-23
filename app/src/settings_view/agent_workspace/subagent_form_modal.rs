use std::path::PathBuf;

use warp_core::ui::theme::color::internal_colors;
use warp_editor::editor::NavigationKey;
use warpui::elements::{
    Border, ChildView, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Empty, Expanded, Fill, Flex, MainAxisSize, MouseStateHandle,
    ParentElement, Radius, ScrollbarWidth, Text, Wrap,
};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{Coords, UiComponent, UiComponentStyles};
use warpui::{
    AppContext, Element, Entity, FocusContext, SingletonEntity, TypedActionView, View, ViewContext,
    ViewHandle,
};

use crate::agent_workspace::subagents::source::{
    KNOWN_EFFORTS, KNOWN_TOOLS, MODEL_SUGGESTIONS, SubagentForm, split_tools,
};
use crate::appearance::Appearance;
use crate::editor::{
    EditorOptions, EditorView, EnterAction, EnterSettings, Event as EditorEvent,
    PropagateAndNoOpNavigationKeys, SingleLineEditorOptions, TextOptions,
};
use crate::view_components::{Dropdown, DropdownItem};

const LABEL_FONT_SIZE: f32 = 12.;
const BODY_MIN_HEIGHT: f32 = 160.;
const BODY_MAX_HEIGHT: f32 = 260.;
const DEFAULT_EFFORT_LABEL: &str = "Default";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Name,
    Description,
    Model,
    OtherTools,
    MaxTurns,
    Body,
}

impl Field {
    const ORDER: [Field; 6] = [
        Field::Name,
        Field::Description,
        Field::Model,
        Field::OtherTools,
        Field::MaxTurns,
        Field::Body,
    ];

    fn next(self) -> Self {
        let index = Self::ORDER.iter().position(|f| *f == self).unwrap_or(0);
        Self::ORDER[(index + 1) % Self::ORDER.len()]
    }

    fn previous(self) -> Self {
        let index = Self::ORDER.iter().position(|f| *f == self).unwrap_or(0);
        Self::ORDER[(index + Self::ORDER.len() - 1) % Self::ORDER.len()]
    }

    fn placeholder(self) -> &'static str {
        match self {
            Field::Name => "reviewer",
            Field::Description => "Reviews the diff; use proactively before merging.",
            Field::Model => "inherit",
            Field::OtherTools => "mcp__acme__search, WebFetch",
            Field::MaxTurns => "No limit",
            Field::Body => "You are a focused subagent. Explain what you do and what you return.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolSelection {
    pub all: bool,
    pub known: Vec<String>,
    pub other: String,
}

pub fn tool_selection(tools: Option<&[String]>) -> ToolSelection {
    match tools {
        None => ToolSelection {
            all: true,
            known: Vec::new(),
            other: String::new(),
        },
        Some(tools) => {
            let (known, other): (Vec<String>, Vec<String>) = tools
                .iter()
                .cloned()
                .partition(|tool| KNOWN_TOOLS.contains(&tool.as_str()));
            ToolSelection {
                all: false,
                known,
                other: other.join(", "),
            }
        }
    }
}

pub struct FormInputs<'a> {
    pub name: &'a str,
    pub description: &'a str,
    pub model: &'a str,
    pub effort: Option<&'a str>,
    pub tools: &'a ToolSelection,
    pub max_turns: &'a str,
    pub body: &'a str,
}

pub fn build_form(inputs: FormInputs<'_>) -> Result<SubagentForm, String> {
    let max_turns = match inputs.max_turns.trim() {
        "" => None,
        text => Some(
            text.parse::<u32>()
                .map_err(|_| "Max turns must be a whole number".to_owned())?,
        ),
    };
    let tools = if inputs.tools.all {
        None
    } else {
        let mut tools: Vec<String> = KNOWN_TOOLS
            .iter()
            .filter(|tool| inputs.tools.known.iter().any(|known| known == *tool))
            .map(|tool| (*tool).to_owned())
            .collect();
        for tool in split_tools(&inputs.tools.other) {
            if !tools.contains(&tool) {
                tools.push(tool);
            }
        }
        Some(tools)
    };
    let model = inputs.model.trim();
    Ok(SubagentForm {
        name: inputs.name.trim().to_owned(),
        description: inputs.description.trim().to_owned(),
        tools,
        model: (!model.is_empty()).then(|| model.to_owned()),
        effort: inputs.effort.map(str::to_owned),
        max_turns,
        body: inputs.body.to_owned(),
    })
}

pub fn title(previous: Option<&PathBuf>) -> &'static str {
    if previous.is_some() {
        "Edit subagent"
    } else {
        "New subagent"
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum SubagentFormAction {
    Cancel,
    Submit,
    ToggleTool(usize),
    ToggleAllTools,
    SetEffort(Option<String>),
    SetModel(String),
}

pub enum SubagentFormEvent {
    Close,
    Submit {
        previous: Option<PathBuf>,
        form: SubagentForm,
    },
}

pub struct SubagentFormModal {
    previous: Option<PathBuf>,
    editors: Vec<(Field, ViewHandle<EditorView>)>,
    model_dropdown: ViewHandle<Dropdown<SubagentFormAction>>,
    effort_dropdown: ViewHandle<Dropdown<SubagentFormAction>>,
    effort: Option<String>,
    tools: ToolSelection,
    tool_buttons: Vec<MouseStateHandle>,
    all_tools_button: MouseStateHandle,
    form_scroll: ClippedScrollStateHandle,
    body_scroll: ClippedScrollStateHandle,
    focused: Field,
    error: Option<String>,
    cancel_button: MouseStateHandle,
    submit_button: MouseStateHandle,
}

impl SubagentFormModal {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let font_family = Appearance::as_ref(ctx).ui_font_family();
        let editors = Field::ORDER
            .into_iter()
            .map(|field| {
                let editor = ctx.add_typed_action_view(move |ctx| {
                    let text = TextOptions {
                        font_family_override: Some(font_family),
                        ..Default::default()
                    };
                    let mut editor = if field == Field::Body {
                        EditorView::new(
                            EditorOptions {
                                text,
                                soft_wrap: true,
                                autogrow: true,
                                propagate_and_no_op_vertical_navigation_keys:
                                    PropagateAndNoOpNavigationKeys::Always,
                                supports_vim_mode: true,
                                single_line: false,
                                enter_settings: EnterSettings {
                                    shift_enter: EnterAction::InsertNewLineIfMultiLine,
                                    enter: EnterAction::InsertNewLineIfMultiLine,
                                    alt_enter: EnterAction::InsertNewLineIfMultiLine,
                                    ..Default::default()
                                },
                                ..Default::default()
                            },
                            ctx,
                        )
                    } else {
                        EditorView::single_line(
                            SingleLineEditorOptions {
                                text,
                                propagate_and_no_op_vertical_navigation_keys:
                                    PropagateAndNoOpNavigationKeys::Always,
                                ..Default::default()
                            },
                            ctx,
                        )
                    };
                    editor.set_placeholder_text(field.placeholder(), ctx);
                    editor
                });
                ctx.subscribe_to_view(&editor, move |me, _, event, ctx| {
                    me.handle_editor_event(field, event, ctx);
                });
                (field, editor)
            })
            .collect();

        let model_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(140.);
            dropdown.set_menu_header_text_override(|_| "Suggestions".to_owned());
            dropdown.set_items(
                MODEL_SUGGESTIONS
                    .iter()
                    .map(|model| {
                        DropdownItem::new(*model, SubagentFormAction::SetModel((*model).to_owned()))
                    })
                    .collect(),
                ctx,
            );
            dropdown
        });
        let effort_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(160.);
            let mut items = vec![DropdownItem::new(
                DEFAULT_EFFORT_LABEL,
                SubagentFormAction::SetEffort(None),
            )];
            items.extend(KNOWN_EFFORTS.iter().map(|effort| {
                DropdownItem::new(
                    *effort,
                    SubagentFormAction::SetEffort(Some((*effort).to_owned())),
                )
            }));
            dropdown.set_items(items, ctx);
            dropdown.set_selected_by_index(0, ctx);
            dropdown
        });

        Self {
            previous: None,
            editors,
            model_dropdown,
            effort_dropdown,
            effort: None,
            tools: tool_selection(None),
            tool_buttons: KNOWN_TOOLS
                .iter()
                .map(|_| MouseStateHandle::default())
                .collect(),
            all_tools_button: Default::default(),
            form_scroll: Default::default(),
            body_scroll: Default::default(),
            focused: Field::Name,
            error: None,
            cancel_button: Default::default(),
            submit_button: Default::default(),
        }
    }

    pub fn on_open(
        &mut self,
        previous: Option<PathBuf>,
        form: SubagentForm,
        ctx: &mut ViewContext<Self>,
    ) {
        self.error = None;
        self.previous = previous;
        let max_turns = form
            .max_turns
            .map(|turns| turns.to_string())
            .unwrap_or_default();
        self.tools = tool_selection(form.tools.as_deref());
        let values = [
            (Field::Name, form.name.clone()),
            (Field::Description, form.description.clone()),
            (Field::Model, form.model.clone().unwrap_or_default()),
            (Field::OtherTools, self.tools.other.clone()),
            (Field::MaxTurns, max_turns),
            (Field::Body, form.body.clone()),
        ];
        for (field, text) in values {
            self.editor(field)
                .update(ctx, |editor, ctx| editor.set_buffer_text(&text, ctx));
        }
        self.set_effort(form.effort, ctx);
        self.focus(Field::Name, ctx);
        ctx.notify();
    }

    pub fn on_close(&mut self, ctx: &mut ViewContext<Self>) {
        self.error = None;
        self.previous = None;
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

    fn editor(&self, field: Field) -> &ViewHandle<EditorView> {
        &self
            .editors
            .iter()
            .find(|(f, _)| *f == field)
            .expect("every field has an editor")
            .1
    }

    fn focus(&mut self, field: Field, ctx: &mut ViewContext<Self>) {
        self.focused = field;
        ctx.focus(self.editor(field));
    }

    fn set_effort(&mut self, effort: Option<String>, ctx: &mut ViewContext<Self>) {
        let index = effort
            .as_deref()
            .and_then(|effort| KNOWN_EFFORTS.iter().position(|known| *known == effort))
            .map_or(0, |index| index + 1);
        self.effort = effort;
        self.effort_dropdown.update(ctx, |dropdown, ctx| {
            dropdown.set_selected_by_index(index, ctx)
        });
        ctx.notify();
    }

    fn text(&self, field: Field, app: &AppContext) -> String {
        self.editor(field).as_ref(app).buffer_text(app)
    }

    fn build(&self, app: &AppContext) -> Result<SubagentForm, String> {
        let tools = ToolSelection {
            other: self.text(Field::OtherTools, app),
            ..self.tools.clone()
        };
        build_form(FormInputs {
            name: &self.text(Field::Name, app),
            description: &self.text(Field::Description, app),
            model: &self.text(Field::Model, app),
            effort: self.effort.as_deref(),
            tools: &tools,
            max_turns: &self.text(Field::MaxTurns, app),
            body: &self.text(Field::Body, app),
        })
    }

    fn submit(&mut self, ctx: &mut ViewContext<Self>) {
        let form = match self.build(ctx) {
            Ok(form) => form,
            Err(error) => return self.set_error(error, ctx),
        };
        let errors = form.validate();
        if !errors.is_empty() {
            return self.set_error(errors.join("; "), ctx);
        }
        ctx.emit(SubagentFormEvent::Submit {
            previous: self.previous.clone(),
            form,
        });
    }

    fn handle_editor_event(
        &mut self,
        field: Field,
        event: &EditorEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            EditorEvent::Focused => self.focused = field,
            EditorEvent::Navigate(NavigationKey::Tab) => self.focus(field.next(), ctx),
            EditorEvent::Navigate(NavigationKey::ShiftTab) => self.focus(field.previous(), ctx),
            EditorEvent::Navigate(NavigationKey::Up) if field == Field::Body => {
                self.editor(field)
                    .update(ctx, |editor, ctx| editor.move_up(ctx));
            }
            EditorEvent::Navigate(NavigationKey::Down) if field == Field::Body => {
                self.editor(field)
                    .update(ctx, |editor, ctx| editor.move_down(ctx));
            }
            EditorEvent::Enter if field != Field::Body => self.submit(ctx),
            EditorEvent::Escape => ctx.emit(SubagentFormEvent::Close),
            EditorEvent::Edited(_) => {
                if self.error.take().is_some() {
                    ctx.notify();
                }
            }
            _ => {}
        }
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

    fn hint(text: &str, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        Container::new(
            Text::new(
                text.to_owned(),
                appearance.ui_font_family(),
                LABEL_FONT_SIZE,
            )
            .with_color(theme.sub_text_color(theme.background()).into())
            .finish(),
        )
        .with_margin_top(4.)
        .finish()
    }

    fn field(&self, field: Field) -> Box<dyn Element> {
        ChildView::new(self.editor(field)).finish()
    }

    fn chip(
        appearance: &Appearance,
        label: &str,
        selected: bool,
        mouse_state: MouseStateHandle,
        action: SubagentFormAction,
    ) -> Box<dyn Element> {
        let variant = if selected {
            ButtonVariant::Accent
        } else {
            ButtonVariant::Secondary
        };
        appearance
            .ui_builder()
            .button(variant, mouse_state)
            .with_centered_text_label(label.to_owned())
            .build()
            .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
            .finish()
    }

    fn render_tools(&self, appearance: &Appearance) -> Box<dyn Element> {
        let mut chips = Wrap::row().with_spacing(6.).with_run_spacing(6.);
        chips.add_child(Self::chip(
            appearance,
            "All tools",
            self.tools.all,
            self.all_tools_button.clone(),
            SubagentFormAction::ToggleAllTools,
        ));
        for (index, (tool, mouse_state)) in KNOWN_TOOLS.iter().zip(&self.tool_buttons).enumerate() {
            let selected = !self.tools.all && self.tools.known.iter().any(|known| known == tool);
            chips.add_child(Self::chip(
                appearance,
                tool,
                selected,
                mouse_state.clone(),
                SubagentFormAction::ToggleTool(index),
            ));
        }
        chips.finish()
    }

    fn render_body_editor(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        ConstrainedBox::new(
            Container::new(
                ClippedScrollable::vertical(
                    self.body_scroll.clone(),
                    ConstrainedBox::new(self.field(Field::Body))
                        .with_min_height(BODY_MIN_HEIGHT)
                        .finish(),
                    ScrollbarWidth::Auto,
                    theme.nonactive_ui_detail().into(),
                    theme.active_ui_detail().into(),
                    Fill::None,
                )
                .finish(),
            )
            .with_background(theme.surface_2())
            .with_border(Border::all(1.).with_border_color(internal_colors::neutral_4(theme)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
            .with_padding_left(8.)
            .with_vertical_padding(6.)
            .finish(),
        )
        .with_max_height(BODY_MAX_HEIGHT)
        .finish()
    }

    fn render_buttons(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let style = UiComponentStyles {
            font_size: Some(14.),
            padding: Some(Coords::uniform(8.).left(12.).right(12.)),
            ..Default::default()
        };
        let status: Box<dyn Element> = match &self.error {
            Some(error) => Text::new(error.clone(), appearance.ui_font_family(), LABEL_FONT_SIZE)
                .with_color(theme.ui_error_color())
                .finish(),
            None => Empty::new().finish(),
        };
        Flex::row()
            .with_main_axis_size(MainAxisSize::Max)
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(Expanded::new(1., status).finish())
            .with_child(
                appearance
                    .ui_builder()
                    .button(ButtonVariant::Secondary, self.cancel_button.clone())
                    .with_text_label("Cancel".to_owned())
                    .with_style(style)
                    .build()
                    .on_click(|ctx, _, _| ctx.dispatch_typed_action(SubagentFormAction::Cancel))
                    .finish(),
            )
            .with_child(
                Container::new(
                    appearance
                        .ui_builder()
                        .button(ButtonVariant::Accent, self.submit_button.clone())
                        .with_text_label("Save".to_owned())
                        .with_style(style)
                        .build()
                        .on_click(|ctx, _, _| ctx.dispatch_typed_action(SubagentFormAction::Submit))
                        .finish(),
                )
                .with_margin_left(12.)
                .finish(),
            )
            .finish()
    }
}

impl Entity for SubagentFormModal {
    type Event = SubagentFormEvent;
}

impl View for SubagentFormModal {
    fn ui_name() -> &'static str {
        "SubagentFormModal"
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus_ctx.is_self_focused() {
            let field = self.focused;
            self.focus(field, ctx);
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let section =
            |child: Box<dyn Element>| Container::new(child).with_margin_bottom(12.).finish();

        let mut form = Flex::column().with_cross_axis_alignment(CrossAxisAlignment::Stretch);
        form.add_child(Self::label("Name", appearance));
        form.add_child(Self::hint(
            "Lowercase letters, digits, '.', '_' or '-'. Renaming moves the file.",
            appearance,
        ));
        form.add_child(section(
            Container::new(self.field(Field::Name))
                .with_margin_top(4.)
                .finish(),
        ));
        form.add_child(Self::label("Description", appearance));
        form.add_child(section(self.field(Field::Description)));
        form.add_child(Self::label("Model", appearance));
        form.add_child(section(
            Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(Expanded::new(1., self.field(Field::Model)).finish())
                .with_child(
                    Container::new(ChildView::new(&self.model_dropdown).finish())
                        .with_margin_left(8.)
                        .finish(),
                )
                .finish(),
        ));
        form.add_child(Self::label("Effort", appearance));
        form.add_child(section(ChildView::new(&self.effort_dropdown).finish()));
        form.add_child(Self::label("Tools", appearance));
        form.add_child(self.render_tools(appearance));
        form.add_child(
            Container::new(self.field(Field::OtherTools))
                .with_margin_top(8.)
                .finish(),
        );
        form.add_child(section(Self::hint(
            "Other tools, comma separated. Ignored while \"All tools\" is on.",
            appearance,
        )));
        form.add_child(Self::label("Max turns", appearance));
        form.add_child(section(self.field(Field::MaxTurns)));
        form.add_child(Self::label("Instructions", appearance));
        form.add_child(self.render_body_editor(appearance));
        form.add_child(section(Self::hint(
            "Blocks between `::: agent claude` and `:::` reach only the listed agents.",
            appearance,
        )));

        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(
                Expanded::new(
                    1.,
                    ClippedScrollable::vertical(
                        self.form_scroll.clone(),
                        Container::new(form.finish())
                            .with_padding_right(12.)
                            .finish(),
                        ScrollbarWidth::Auto,
                        theme.nonactive_ui_detail().into(),
                        theme.active_ui_detail().into(),
                        Fill::None,
                    )
                    .finish(),
                )
                .finish(),
            )
            .with_child(
                Container::new(self.render_buttons(appearance))
                    .with_margin_top(12.)
                    .finish(),
            )
            .finish()
    }
}

impl TypedActionView for SubagentFormModal {
    type Action = SubagentFormAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            SubagentFormAction::Cancel => ctx.emit(SubagentFormEvent::Close),
            SubagentFormAction::Submit => self.submit(ctx),
            SubagentFormAction::ToggleTool(index) => {
                if let Some(tool) = KNOWN_TOOLS.get(*index) {
                    if self.tools.all {
                        self.tools.all = false;
                        self.tools.known.clear();
                    }
                    if let Some(position) = self.tools.known.iter().position(|t| t == tool) {
                        self.tools.known.remove(position);
                    } else {
                        self.tools.known.push((*tool).to_owned());
                    }
                }
                self.error = None;
                ctx.notify();
            }
            SubagentFormAction::ToggleAllTools => {
                self.tools.all = !self.tools.all;
                self.error = None;
                ctx.notify();
            }
            SubagentFormAction::SetEffort(effort) => self.set_effort(effort.clone(), ctx),
            SubagentFormAction::SetModel(model) => {
                let model = model.clone();
                self.editor(Field::Model)
                    .update(ctx, |editor, ctx| editor.set_buffer_text(&model, ctx));
                ctx.notify();
            }
        }
    }
}

#[cfg(test)]
#[path = "subagent_form_modal_tests.rs"]
mod tests;
