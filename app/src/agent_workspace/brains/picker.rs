use std::collections::HashMap;

use pathfinder_color::ColorU;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::{
    Border, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container, CornerRadius,
    CrossAxisAlignment, DropShadow, Element, Empty, Flex, Hoverable, MouseStateHandle,
    ParentElement, Radius, ScrollbarWidth, Shrinkable, Text, Wrap,
};
use warpui::fonts::{Properties, Weight};
use warpui::keymap::FixedBinding;
use warpui::keymap::macros::*;
use warpui::platform::Cursor;
use warpui::text_layout::ClipConfig;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{UiComponent as _, UiComponentStyles};
use warpui::{
    AppContext, Entity, FocusContext, SingletonEntity as _, TypedActionView, View, ViewContext,
    ViewHandle,
};

use super::picker_model::{FocusMove, PickerBrain, PickerState, SearchEnter};
use super::{BrainsModel, BrainsModelEvent};
use crate::agent_workspace::ids::BrainName;
use crate::appearance::Appearance;
use warp_editor::editor::NavigationKey;

use crate::editor::{
    EditorView, Event as EditorEvent, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions,
    TextOptions,
};
use crate::ui_components::icons::Icon;

pub const NO_MEMORY_LABEL: &str = "None (no memory)";
pub const UNLOAD_ALL_LABEL: &str = "Unload all";
pub const MANAGE_LABEL: &str = "Manage brains…";
pub const SEARCH_PLACEHOLDER: &str = "Search brains";

pub const TILE_WIDTH: f32 = 148.;
pub const TILE_HEIGHT: f32 = 70.;
pub const TILE_SPACING: f32 = 8.;
pub const PICKER_PADDING: f32 = 12.;

const PICKER_CONTEXT: &str = "AgentWorkspaceBrainsPicker";
const GRID_FOCUSED: &str = "GridFocused";
const DROP_SHADOW_COLOR: ColorU = ColorU {
    r: 0,
    g: 0,
    b: 0,
    a: 48,
};

pub fn init(app: &mut AppContext) {
    let context = id!(PICKER_CONTEXT);
    app.register_fixed_bindings(vec![
        FixedBinding::new(
            "up",
            BrainsPickerAction::Move(FocusMove::Up),
            context.clone(),
        ),
        FixedBinding::new(
            "down",
            BrainsPickerAction::Move(FocusMove::Down),
            context.clone(),
        ),
        FixedBinding::new(
            "left",
            BrainsPickerAction::Move(FocusMove::Left),
            context.clone(),
        ),
        FixedBinding::new(
            "right",
            BrainsPickerAction::Move(FocusMove::Right),
            context.clone(),
        ),
        FixedBinding::new(
            "space",
            BrainsPickerAction::ToggleFocused,
            context.clone() & id!(GRID_FOCUSED),
        ),
        FixedBinding::new(
            "enter",
            BrainsPickerAction::ToggleFocused,
            context.clone() & id!(GRID_FOCUSED),
        ),
        FixedBinding::new("escape", BrainsPickerAction::Close, context),
    ]);
}

pub fn picker_width(columns: usize) -> f32 {
    let columns = columns.max(1) as f32;
    columns * TILE_WIDTH + (columns - 1.) * TILE_SPACING + 2. * PICKER_PADDING
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearAction {
    NoMemory,
    UnloadAll,
}

impl ClearAction {
    pub fn label(self) -> &'static str {
        match self {
            ClearAction::NoMemory => NO_MEMORY_LABEL,
            ClearAction::UnloadAll => UNLOAD_ALL_LABEL,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainsPickerOptions {
    pub clear_action: ClearAction,
    pub show_manage: bool,
    pub columns: usize,
    pub max_grid_height: f32,
    pub floating: bool,
}

impl BrainsPickerOptions {
    pub fn tab_sidecar() -> Self {
        Self {
            clear_action: ClearAction::UnloadAll,
            show_manage: true,
            columns: 3,
            max_grid_height: 260.,
            floating: true,
        }
    }

    pub fn launch_modal() -> Self {
        Self {
            clear_action: ClearAction::NoMemory,
            show_manage: false,
            columns: 3,
            max_grid_height: 240.,
            floating: false,
        }
    }

    pub fn settings_page() -> Self {
        Self {
            clear_action: ClearAction::NoMemory,
            show_manage: false,
            columns: 4,
            max_grid_height: 320.,
            floating: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsPickerEvent {
    Changed(Vec<BrainName>),
    Submit,
    Close,
    Manage,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsPickerAction {
    Toggle(BrainName),
    Clear,
    Manage,
    Move(FocusMove),
    ToggleFocused,
    Close,
}

pub struct BrainsPicker {
    options: BrainsPickerOptions,
    state: PickerState,
    search: ViewHandle<EditorView>,
    tiles: HashMap<String, MouseStateHandle>,
    scroll: ClippedScrollStateHandle,
    clear_button: MouseStateHandle,
    manage_button: MouseStateHandle,
}

impl BrainsPicker {
    pub fn new(options: BrainsPickerOptions, ctx: &mut ViewContext<Self>) -> Self {
        let search = ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let mut editor = EditorView::single_line(
                SingleLineEditorOptions {
                    text: TextOptions::ui_text(Some(appearance.ui_font_size()), appearance),
                    select_all_on_focus: true,
                    clear_selections_on_blur: true,
                    propagate_and_no_op_vertical_navigation_keys:
                        PropagateAndNoOpNavigationKeys::Always,
                    ..Default::default()
                },
                ctx,
            );
            editor.set_placeholder_text(SEARCH_PLACEHOLDER, ctx);
            editor
        });
        ctx.subscribe_to_view(&search, |me, editor, event, ctx| {
            me.handle_search_event(editor, event, ctx);
        });
        if ctx.has_singleton_model::<BrainsModel>() {
            let model = BrainsModel::handle(ctx);
            ctx.subscribe_to_model(&model, |me, model, event, ctx| {
                if matches!(event, BrainsModelEvent::Changed) {
                    let known = model.as_ref(ctx).brains().to_vec();
                    me.state.set_known(&known);
                    me.sync_tiles();
                    ctx.notify();
                }
            });
        }
        let mut picker = Self {
            options,
            state: PickerState::default(),
            search,
            tiles: HashMap::new(),
            scroll: ClippedScrollStateHandle::default(),
            clear_button: MouseStateHandle::default(),
            manage_button: MouseStateHandle::default(),
        };
        let known = known_brains(ctx);
        picker.state.reset(&known, &[]);
        picker.sync_tiles();
        picker
    }

    pub fn options(&self) -> BrainsPickerOptions {
        self.options
    }

    pub fn selected(&self) -> &[BrainName] {
        self.state.selected()
    }

    pub fn open(&mut self, selected: &[BrainName], ctx: &mut ViewContext<Self>) {
        let known = known_brains(ctx);
        self.state.reset(&known, selected);
        self.state.set_query("");
        self.state.set_focus(None);
        self.search
            .update(ctx, |editor, ctx| editor.set_buffer_text("", ctx));
        self.sync_tiles();
        ctx.notify();
    }

    pub fn set_selected(&mut self, selected: &[BrainName], ctx: &mut ViewContext<Self>) {
        if self.state.selected() == selected {
            return;
        }
        self.state.set_selected(selected);
        self.sync_tiles();
        ctx.notify();
    }

    pub fn focus_search(&mut self, ctx: &mut ViewContext<Self>) {
        self.state.set_focus(None);
        ctx.focus(&self.search);
        ctx.notify();
    }

    fn sync_tiles(&mut self) {
        let names: Vec<String> = self
            .state
            .brains()
            .iter()
            .map(|brain| brain.name.to_string())
            .collect();
        self.tiles.retain(|name, _| names.contains(name));
        for name in names {
            self.tiles.entry(name).or_default();
        }
    }

    fn emit_changed(&self, ctx: &mut ViewContext<Self>) {
        ctx.emit(BrainsPickerEvent::Changed(self.state.selected().to_vec()));
    }

    fn handle_search_event(
        &mut self,
        editor: ViewHandle<EditorView>,
        event: &EditorEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            EditorEvent::Edited(_) => {
                let query = editor.as_ref(ctx).buffer_text(ctx);
                self.state.set_query(&query);
                ctx.notify();
            }
            EditorEvent::Navigate(NavigationKey::Down) => {
                if self
                    .state
                    .move_focus(FocusMove::Down, self.options.columns)
                    .is_some()
                {
                    ctx.focus_self();
                }
                ctx.notify();
            }
            EditorEvent::Enter => match self.state.search_enter() {
                SearchEnter::Toggle => {
                    if self.state.toggle_focused() {
                        self.emit_changed(ctx);
                    }
                    self.search
                        .update(ctx, |editor, ctx| editor.set_buffer_text("", ctx));
                    self.state.set_query("");
                    ctx.notify();
                }
                SearchEnter::FocusFirst => {
                    self.state.set_focus(Some(0));
                    ctx.focus_self();
                    ctx.notify();
                }
                SearchEnter::Submit => ctx.emit(BrainsPickerEvent::Submit),
            },
            EditorEvent::Escape => ctx.emit(BrainsPickerEvent::Close),
            _ => {}
        }
    }

    fn render_tile(
        &self,
        brain: &PickerBrain,
        focused: bool,
        appearance: &Appearance,
    ) -> Option<Box<dyn Element>> {
        let state = self.tiles.get(brain.name.as_str())?.clone();
        let theme = appearance.theme();
        let selected = self.state.is_selected(&brain.name);
        let font = appearance.ui_font_family();
        let font_size = appearance.ui_builder().ui_font_size();
        let primary: ColorU = theme.active_ui_text_color().into();
        let secondary: ColorU = theme.nonactive_ui_text_color().into();
        let accent = theme.accent();
        let outline = theme.outline();
        let selected_fill = internal_colors::accent_overlay_2(theme);
        let name = brain.name.to_string();
        let title = brain.title.clone();
        let counts = brain.counts_label();
        let shared = brain.shared;
        let check_color = theme.accent();
        let shared_color = theme.nonactive_ui_text_color();
        let toggle = brain.name.clone();

        let tile = Hoverable::new(state, move |hover| {
            let mut header = Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(4.)
                .with_child(
                    Shrinkable::new(
                        1.,
                        Text::new_inline(name.clone(), font, font_size)
                            .with_style(Properties::default().weight(Weight::Bold))
                            .with_color(primary)
                            .with_clip(ClipConfig::end())
                            .finish(),
                    )
                    .finish(),
                );
            if shared {
                header.add_child(
                    ConstrainedBox::new(Icon::Users.to_warpui_icon(shared_color).finish())
                        .with_width(12.)
                        .with_height(12.)
                        .finish(),
                );
            }
            if selected {
                header.add_child(
                    ConstrainedBox::new(Icon::Check.to_warpui_icon(check_color).finish())
                        .with_width(14.)
                        .with_height(14.)
                        .finish(),
                );
            }
            let subtitle = match &title {
                Some(title) => Text::new_inline(title.clone(), font, font_size - 1.)
                    .with_color(secondary)
                    .with_clip(ClipConfig::end())
                    .finish(),
                None => Empty::new().finish(),
            };
            let content = Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(3.)
                .with_child(header.finish())
                .with_child(subtitle)
                .with_child(
                    Text::new_inline(counts.clone(), font, font_size - 1.)
                        .with_color(secondary)
                        .with_clip(ClipConfig::end())
                        .finish(),
                )
                .finish();
            let highlighted = selected || focused || hover.is_hovered();
            let border_width = if focused { 2. } else { 1. };
            let border_fill = if highlighted { accent } else { outline };
            let mut container = Container::new(content)
                .with_uniform_padding(8. - border_width)
                .with_border(Border::all(border_width).with_border_fill(border_fill))
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)));
            if selected {
                container = container.with_background(selected_fill);
            }
            container.finish()
        })
        .with_cursor(Cursor::PointingHand)
        .on_click(move |ctx, _, _| {
            ctx.dispatch_typed_action(BrainsPickerAction::Toggle(toggle.clone()))
        })
        .finish();

        Some(
            ConstrainedBox::new(tile)
                .with_width(TILE_WIDTH)
                .with_height(TILE_HEIGHT)
                .finish(),
        )
    }

    fn render_actions(&self, appearance: &Appearance) -> Box<dyn Element> {
        let clear_variant = match self.options.clear_action {
            ClearAction::NoMemory if self.state.selected().is_empty() => ButtonVariant::Accent,
            _ => ButtonVariant::Secondary,
        };
        let clear = appearance
            .ui_builder()
            .button(clear_variant, self.clear_button.clone())
            .with_centered_text_label(self.options.clear_action.label().to_owned())
            .build();
        let clear = if self.options.clear_action == ClearAction::UnloadAll
            && self.state.selected().is_empty()
        {
            clear.disable().finish()
        } else {
            clear
                .on_click(|ctx, _, _| ctx.dispatch_typed_action(BrainsPickerAction::Clear))
                .finish()
        };
        let mut row = Wrap::row()
            .with_spacing(TILE_SPACING)
            .with_run_spacing(TILE_SPACING)
            .with_child(clear);
        if self.options.show_manage {
            row.add_child(
                appearance
                    .ui_builder()
                    .button(ButtonVariant::Secondary, self.manage_button.clone())
                    .with_centered_text_label(MANAGE_LABEL.to_owned())
                    .build()
                    .on_click(|ctx, _, _| ctx.dispatch_typed_action(BrainsPickerAction::Manage))
                    .finish(),
            );
        }
        row.finish()
    }
}

fn known_brains(ctx: &AppContext) -> Vec<crate::agent_workspace::gaze::types::Brain> {
    if ctx.has_singleton_model::<BrainsModel>() {
        BrainsModel::as_ref(ctx).brains().to_vec()
    } else {
        Vec::new()
    }
}

impl Entity for BrainsPicker {
    type Event = BrainsPickerEvent;
}

impl TypedActionView for BrainsPicker {
    type Action = BrainsPickerAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainsPickerAction::Toggle(brain) => {
                if self.state.toggle(brain) {
                    self.emit_changed(ctx);
                }
                ctx.notify();
            }
            BrainsPickerAction::Clear => {
                if self.state.clear() {
                    self.emit_changed(ctx);
                }
                ctx.notify();
            }
            BrainsPickerAction::Manage => ctx.emit(BrainsPickerEvent::Manage),
            BrainsPickerAction::Move(direction) => {
                if self
                    .state
                    .move_focus(*direction, self.options.columns)
                    .is_none()
                {
                    ctx.focus(&self.search);
                }
                ctx.notify();
            }
            BrainsPickerAction::ToggleFocused => {
                if self.state.focus().is_some() && self.state.toggle_focused() {
                    self.emit_changed(ctx);
                }
                ctx.notify();
            }
            BrainsPickerAction::Close => ctx.emit(BrainsPickerEvent::Close),
        }
    }
}

impl View for BrainsPicker {
    fn ui_name() -> &'static str {
        PICKER_CONTEXT
    }

    fn keymap_context(&self, _: &AppContext) -> warpui::keymap::Context {
        let mut context = Self::default_keymap_context();
        if self.state.focus().is_some() {
            context.set.insert(GRID_FOCUSED);
        }
        context
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus_ctx.is_self_focused() && self.state.focus().is_none() {
            ctx.focus(&self.search);
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let font_size = appearance.ui_builder().ui_font_size();

        let search = appearance
            .ui_builder()
            .text_input(self.search.clone())
            .with_style(UiComponentStyles {
                background: Some(theme.surface_2().into()),
                ..Default::default()
            })
            .build()
            .finish();

        let visible = self.state.visible();
        let focus = self.state.focus();
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(10.)
            .with_child(search);

        if visible.is_empty() {
            let message = if self.state.brains().is_empty() {
                "No brains yet"
            } else {
                "No brains match"
            };
            column.add_child(
                Text::new(message.to_owned(), appearance.ui_font_family(), font_size)
                    .with_color(theme.nonactive_ui_text_color().into())
                    .finish(),
            );
        } else {
            let mut grid = Wrap::row()
                .with_spacing(TILE_SPACING)
                .with_run_spacing(TILE_SPACING);
            for (index, brain) in visible.iter().enumerate() {
                if let Some(tile) = self.render_tile(brain, focus == Some(index), appearance) {
                    grid.add_child(tile);
                }
            }
            let scrollable = ClippedScrollable::vertical(
                self.scroll.clone(),
                grid.finish(),
                ScrollbarWidth::Auto,
                theme.nonactive_ui_text_color().into(),
                theme.active_ui_text_color().into(),
                warpui::elements::Fill::None,
            )
            .with_overlayed_scrollbar()
            .with_padding_start(0.)
            .with_padding_end(0.)
            .finish();
            column.add_child(
                ConstrainedBox::new(scrollable)
                    .with_max_height(self.options.max_grid_height)
                    .finish(),
            );
        }
        column.add_child(self.render_actions(appearance));

        let content = column.finish();
        if !self.options.floating {
            return content;
        }
        ConstrainedBox::new(
            Container::new(content)
                .with_uniform_padding(PICKER_PADDING)
                .with_background(theme.surface_1())
                .with_border(Border::all(1.).with_border_fill(theme.outline()))
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(8.)))
                .with_drop_shadow(DropShadow::new_with_standard_offset_and_spread(
                    DROP_SHADOW_COLOR,
                ))
                .finish(),
        )
        .with_width(picker_width(self.options.columns))
        .finish()
    }
}
