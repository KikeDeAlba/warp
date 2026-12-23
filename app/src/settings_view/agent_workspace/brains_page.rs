use std::collections::HashMap;
use std::time::Duration;

use settings::Setting as _;
use warp_errors::report_if_error;
use warpui::elements::{
    Border, Container, CrossAxisAlignment, Element, Expanded, Flex, Hoverable, MouseStateHandle,
    ParentElement, Text, Wrap,
};
use warpui::fonts::{Properties, Weight};
use warpui::keymap::ContextPredicate;
use warpui::platform::Cursor;
use warpui::prelude::ChildView;
use warpui::r#async::Timer;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{UiComponent, UiComponentStyles};
use warpui::{
    Action, AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use super::AgentWorkspacePageEvent;
use super::brain_detail_view::{BrainDetailEvent, BrainDetailView};
use super::brain_merge_modal::{BrainPickerEvent, BrainPickerModal, BrainPickerPurpose};
use super::brain_name_modal::{BrainNameModal, BrainNameModalEvent, BrainNameMode};
use crate::agent_workspace;
use crate::agent_workspace::brains::{BrainsModel, BrainsModelEvent, error_message};
use crate::agent_workspace::gaze::status::{self as gaze_status, is_status_unsupported};
use crate::agent_workspace::gaze::types::{Brain, GazeStatus, PendingNote};
use crate::agent_workspace::gaze::{GazeAvailability, GazeClient};
use crate::agent_workspace::ids::BrainName;
use crate::agent_workspace::session::AgentWorkspaceModel;
use crate::agent_workspace::settings::{AgentWorkspaceSettings, parse_brain_list};
use crate::appearance::Appearance;
use crate::editor::{EditorView, Event as EditorEvent, SingleLineEditorOptions, TextOptions};
use crate::settings_view::settings_page::{
    CONTENT_FONT_SIZE, MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle,
    SettingsWidget, render_sub_header,
};
use crate::settings_view::{SettingsAction, SettingsSection, editor_text_colors};
use crate::view_components::ToastFlavor;

const PAGE_TITLE: &str = "Brains";
const ROW_SPACING: f32 = 10.;
const COMPACT_ROW_PADDING: f32 = 6.;
const STATUS_RELOAD_DELAY: Duration = Duration::from_millis(1500);

#[derive(Clone, Debug)]
pub enum BrainsPageAction {
    Refresh,
    OpenCreate,
    OpenBrain(BrainName),
    RefreshStatus,
    RestartDaemon,
    ToggleDefault(BrainName),
    OpenAssign(String),
    Discard(String),
    SaveGazePath,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InlineForm {
    Name,
    Picker,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum StatusState {
    #[default]
    Unknown,
    Loading,
    Loaded(GazeStatus),
    Unsupported,
    Failed(String),
}

#[derive(Default)]
struct BrainRowState {
    open: MouseStateHandle,
    default_checkbox: MouseStateHandle,
}

#[derive(Default)]
struct PendingRowState {
    assign: MouseStateHandle,
    discard: MouseStateHandle,
}

pub struct BrainsPageView {
    page: PageType<Self>,
    name_modal: ViewHandle<BrainNameModal>,
    picker: ViewHandle<BrainPickerModal>,
    detail: ViewHandle<BrainDetailView>,
    detail_open: bool,
    follow_brain: Option<BrainName>,
    search_editor: ViewHandle<EditorView>,
    status: StatusState,
    restarting: bool,
    status_refresh_button: MouseStateHandle,
    restart_button: MouseStateHandle,
    form: Option<InlineForm>,
    brain_rows: HashMap<String, BrainRowState>,
    pending_rows: HashMap<String, PendingRowState>,
    gaze_path_editor: ViewHandle<EditorView>,
    save_gaze_path_button: MouseStateHandle,
    create_button: MouseStateHandle,
    refresh_button: MouseStateHandle,
}

impl BrainsPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![
            Box::new(GazeStatusWidget),
            Box::new(BrainListWidget),
            Box::new(DefaultBrainsWidget),
            Box::new(PendingNotesWidget),
            Box::new(GazeDaemonWidget),
        ];

        let name_modal = ctx.add_typed_action_view(BrainNameModal::new);
        ctx.subscribe_to_view(&name_modal, |me, _, event, ctx| {
            me.handle_name_modal_event(event, ctx);
        });
        let picker = ctx.add_typed_action_view(BrainPickerModal::new);
        ctx.subscribe_to_view(&picker, |me, _, event, ctx| {
            me.handle_picker_event(event, ctx);
        });

        let detail = ctx.add_typed_action_view(BrainDetailView::new);
        ctx.subscribe_to_view(&detail, |me, _, event, ctx| {
            me.handle_detail_event(event, ctx);
        });

        let search_editor = ctx.add_typed_action_view(|ctx| {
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
            editor.set_placeholder_text("Search brains", ctx);
            editor
        });
        ctx.subscribe_to_view(&search_editor, |me, _, event, ctx| match event {
            EditorEvent::Edited(_) => ctx.notify(),
            EditorEvent::Enter => me.open_single_match(ctx),
            _ => {}
        });

        let gaze_path_editor = ctx.add_typed_action_view(|ctx| {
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
            editor.set_placeholder_text("/Users/demo/.local/bin/gaze", ctx);
            editor
        });
        if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            let configured = AgentWorkspaceSettings::as_ref(ctx)
                .gaze_path
                .value()
                .clone();
            gaze_path_editor.update(ctx, |editor, ctx| editor.set_buffer_text(&configured, ctx));
        }
        ctx.subscribe_to_view(&gaze_path_editor, |me, _, event, ctx| {
            if let EditorEvent::Enter = event {
                me.save_gaze_path(ctx);
            }
        });

        if ctx.has_singleton_model::<BrainsModel>() {
            ctx.subscribe_to_model(&BrainsModel::handle(ctx), |me, _, event, ctx| {
                me.handle_brains_event(event, ctx);
            });
        }
        if ctx.has_singleton_model::<AgentWorkspaceModel>() {
            ctx.subscribe_to_model(&AgentWorkspaceModel::handle(ctx), |_, _, _, ctx| {
                ctx.notify();
            });
        }

        let mut view = Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new(PAGE_TITLE))),
            name_modal,
            picker,
            detail,
            detail_open: false,
            follow_brain: None,
            search_editor,
            status: StatusState::Unknown,
            restarting: false,
            status_refresh_button: MouseStateHandle::default(),
            restart_button: MouseStateHandle::default(),
            form: None,
            brain_rows: HashMap::new(),
            pending_rows: HashMap::new(),
            gaze_path_editor,
            save_gaze_path_button: MouseStateHandle::default(),
            create_button: MouseStateHandle::default(),
            refresh_button: MouseStateHandle::default(),
        };
        view.sync_row_states(ctx);
        view
    }

    fn handle_brains_event(&mut self, event: &BrainsModelEvent, ctx: &mut ViewContext<Self>) {
        match event {
            BrainsModelEvent::Changed => {}
            BrainsModelEvent::OperationSucceeded(message) => {
                self.form = None;
                self.show_toast(message.clone(), ToastFlavor::Success, ctx);
            }
            BrainsModelEvent::OperationFailed(message) => {
                self.follow_brain = None;
                self.show_toast(message.clone(), ToastFlavor::Error, ctx);
            }
            BrainsModelEvent::RemovalNeedsForce(brain) => {
                let brain = brain.clone();
                self.detail.update(ctx, |detail, ctx| {
                    if detail.brain() == Some(&brain) {
                        detail.offer_force_delete(ctx);
                    }
                });
            }
        }
        self.sync_row_states(ctx);
        self.sync_detail(ctx);
        ctx.notify();
    }

    fn handle_detail_event(&mut self, event: &BrainDetailEvent, ctx: &mut ViewContext<Self>) {
        match event {
            BrainDetailEvent::Back => self.close_detail(ctx),
            BrainDetailEvent::Rename(brain) => {
                self.form = Some(InlineForm::Name);
                let mode = BrainNameMode::Rename {
                    from: brain.clone(),
                };
                self.name_modal
                    .update(ctx, |modal, ctx| modal.open(mode, ctx));
            }
            BrainDetailEvent::Merge(brain) => {
                self.form = Some(InlineForm::Picker);
                let known = Self::known_brains(ctx);
                let purpose = BrainPickerPurpose::Merge {
                    from: brain.clone(),
                };
                self.picker
                    .update(ctx, |picker, ctx| picker.open(purpose, &known, &[], ctx));
            }
            BrainDetailEvent::Changed => {
                self.update_brains(ctx, |model, ctx| model.refresh_brains(ctx));
            }
            BrainDetailEvent::ShowToast { message, flavor } => {
                self.show_toast(message.clone(), *flavor, ctx);
            }
        }
        ctx.notify();
    }

    fn open_detail(&mut self, brain: BrainName, ctx: &mut ViewContext<Self>) {
        self.form = None;
        self.follow_brain = None;
        self.detail_open = true;
        self.detail.update(ctx, |detail, ctx| detail.open(brain, ctx));
        self.update_brains(ctx, |model, ctx| model.refresh_pending(ctx));
        ctx.notify();
    }

    fn close_detail(&mut self, ctx: &mut ViewContext<Self>) {
        self.form = None;
        self.follow_brain = None;
        self.detail_open = false;
        ctx.focus(&self.search_editor);
        ctx.notify();
    }

    fn open_single_match(&mut self, ctx: &mut ViewContext<Self>) {
        if !ctx.has_singleton_model::<BrainsModel>() {
            return;
        }
        let query = self.search_editor.as_ref(ctx).buffer_text(ctx);
        let matches = filter_brains(BrainsModel::as_ref(ctx).brains(), &query);
        if let [only] = matches.as_slice()
            && let Ok(brain) = BrainName::new(only.name.as_str())
        {
            self.open_detail(brain, ctx);
        }
    }

    fn sync_detail(&mut self, ctx: &mut ViewContext<Self>) {
        if !self.detail_open || !ctx.has_singleton_model::<BrainsModel>() {
            return;
        }
        let model = BrainsModel::as_ref(ctx);
        if model.is_loading() {
            return;
        }
        let exists = |name: &BrainName| model.brains().iter().any(|b| b.name == name.as_str());
        let Some(current) = self.detail.as_ref(ctx).brain().cloned() else {
            return;
        };
        if exists(&current) {
            return;
        }
        match self.follow_brain.take().filter(|brain| exists(brain)) {
            Some(brain) => self.detail.update(ctx, |detail, ctx| detail.open(brain, ctx)),
            None => self.detail_open = false,
        }
    }

    fn load_status(&mut self, ctx: &mut ViewContext<Self>) {
        if !ctx.has_singleton_model::<GazeClient>() || self.status == StatusState::Loading {
            return;
        }
        self.status = StatusState::Loading;
        let client = GazeClient::as_ref(ctx).clone();
        let future = gaze_status::gaze_status(&client, ctx);
        ctx.spawn(future, |me, result, ctx| {
            me.status = match result {
                Ok(status) => StatusState::Loaded(status),
                Err(err) if is_status_unsupported(&err) => StatusState::Unsupported,
                Err(err) => StatusState::Failed(error_message(&err)),
            };
            ctx.notify();
        });
        ctx.notify();
    }

    fn restart_daemon(&mut self, ctx: &mut ViewContext<Self>) {
        if self.restarting {
            return;
        }
        self.restarting = true;
        ctx.spawn(gaze_status::restart_daemon(), |me, result, ctx| {
            me.restarting = false;
            match result {
                Ok(()) => {
                    me.show_toast(
                        "Restarted the gaze daemon".to_owned(),
                        ToastFlavor::Success,
                        ctx,
                    );
                    ctx.spawn(Timer::after(STATUS_RELOAD_DELAY), |me, _, ctx| {
                        me.load_status(ctx);
                    });
                }
                Err(message) => me.show_toast(message, ToastFlavor::Error, ctx),
            }
            ctx.notify();
        });
        ctx.notify();
    }

    fn handle_name_modal_event(
        &mut self,
        event: &BrainNameModalEvent,
        ctx: &mut ViewContext<Self>,
    ) {
        match event {
            BrainNameModalEvent::Submit { mode, name, title } => {
                let (mode, name, title) = (mode.clone(), name.clone(), title.clone());
                if matches!(mode, BrainNameMode::Rename { .. }) {
                    self.follow_brain = Some(name.clone());
                }
                self.update_brains(ctx, move |model, ctx| match mode {
                    BrainNameMode::Create => model.create_brain(name, title, ctx),
                    BrainNameMode::Rename { from } => model.rename_brain(from, name, ctx),
                });
            }
            BrainNameModalEvent::Cancel => {
                self.form = None;
                ctx.notify();
            }
        }
    }

    fn handle_picker_event(&mut self, event: &BrainPickerEvent, ctx: &mut ViewContext<Self>) {
        match event {
            BrainPickerEvent::Picked { purpose, brain } => {
                let (purpose, brain) = (purpose.clone(), brain.clone());
                if matches!(purpose, BrainPickerPurpose::Merge { .. }) {
                    self.follow_brain = Some(brain.clone());
                }
                self.update_brains(ctx, move |model, ctx| match purpose {
                    BrainPickerPurpose::Merge { from } => model.merge_brain(from, brain, ctx),
                    BrainPickerPurpose::Assign { pending_id, .. } => {
                        model.assign_pending(pending_id, brain, ctx)
                    }
                });
                self.form = None;
            }
            BrainPickerEvent::Cancel => self.form = None,
        }
        ctx.notify();
    }

    fn update_brains(
        &mut self,
        ctx: &mut ViewContext<Self>,
        update: impl FnOnce(&mut BrainsModel, &mut warpui::ModelContext<BrainsModel>),
    ) {
        if ctx.has_singleton_model::<BrainsModel>() {
            BrainsModel::handle(ctx).update(ctx, update);
        }
    }

    fn show_toast(&self, message: String, flavor: ToastFlavor, ctx: &mut ViewContext<Self>) {
        ctx.emit(AgentWorkspacePageEvent::ShowToast { message, flavor });
    }

    /// Keeps one set of mouse states per listed brain and pending note.
    fn sync_row_states(&mut self, ctx: &AppContext) {
        if !ctx.has_singleton_model::<BrainsModel>() {
            return;
        }
        let model = BrainsModel::as_ref(ctx);
        let brain_names: Vec<String> = model.brains().iter().map(|b| b.name.clone()).collect();
        self.brain_rows.retain(|name, _| brain_names.contains(name));
        for name in brain_names {
            self.brain_rows.entry(name).or_default();
        }
        let pending_ids: Vec<String> = model.pending().iter().map(|n| n.id.clone()).collect();
        self.pending_rows.retain(|id, _| pending_ids.contains(id));
        for id in pending_ids {
            self.pending_rows.entry(id).or_default();
        }
    }

    fn known_brains(ctx: &AppContext) -> Vec<BrainName> {
        if !ctx.has_singleton_model::<BrainsModel>() {
            return Vec::new();
        }
        BrainsModel::as_ref(ctx)
            .brains()
            .iter()
            .filter_map(|brain| BrainName::new(brain.name.as_str()).ok())
            .collect()
    }

    fn save_gaze_path(&mut self, ctx: &mut ViewContext<Self>) {
        if !ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            return;
        }
        let path = self
            .gaze_path_editor
            .as_ref(ctx)
            .buffer_text(ctx)
            .trim()
            .to_owned();
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.gaze_path.set_value(path, ctx));
        });
        self.update_brains(ctx, |model, ctx| model.refresh_all(ctx));
    }
}

/// A button that dispatches `action` when clicked, or a disabled button without one.
pub(super) fn render_button<A: Action + Clone>(
    appearance: &Appearance,
    label: &str,
    variant: ButtonVariant,
    mouse_state: MouseStateHandle,
    action: Option<A>,
) -> Box<dyn Element> {
    let button = appearance
        .ui_builder()
        .button(variant, mouse_state)
        .with_centered_text_label(label.to_owned())
        .build();
    match action {
        Some(action) => button
            .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
            .finish(),
        None => button.disable().finish(),
    }
}

fn body_text(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_color(appearance.theme().active_ui_text_color().into())
    .finish()
}

fn secondary_text(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_color(appearance.theme().nonactive_ui_text_color().into())
    .finish()
}

fn strong_text(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_style(Properties::default().weight(Weight::Bold))
    .with_color(appearance.theme().active_ui_text_color().into())
    .finish()
}

fn row_container(appearance: &Appearance, child: Box<dyn Element>) -> Box<dyn Element> {
    Container::new(child)
        .with_padding_top(ROW_SPACING)
        .with_padding_bottom(ROW_SPACING)
        .with_border(Border::bottom(1.).with_border_fill(appearance.theme().outline()))
        .finish()
}

pub fn filter_brains<'a>(brains: &'a [Brain], query: &str) -> Vec<&'a Brain> {
    let terms: Vec<String> = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect();
    brains
        .iter()
        .filter(|brain| {
            let haystack = format!(
                "{} {}",
                brain.name,
                brain.title.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            terms.iter().all(|term| haystack.contains(term.as_str()))
        })
        .collect()
}

pub fn count_label(shown: usize, total: usize) -> String {
    format!("{shown} of {total}")
}

/// Counts shown under a brain's name.
pub fn brain_summary(brain: &Brain, tabs: usize) -> String {
    let plural = |count: u64, word: &str| {
        if count == 1 {
            format!("1 {word}")
        } else {
            format!("{count} {word}s")
        }
    };
    format!(
        "{} · {} · {} pending · {}",
        plural(brain.notes, "note"),
        plural(brain.rules, "rule"),
        brain.pending,
        plural(tabs as u64, "tab"),
    )
}

/// Where a pending note came from, e.g. `claude · /Users/demo/dev/acme`.
pub fn pending_source_label(note: &PendingNote) -> Option<String> {
    let source = note.source.as_ref()?;
    let parts: Vec<&str> = [source.agent.as_deref(), source.cwd.as_deref()]
        .into_iter()
        .flatten()
        .collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

fn is_gaze_unavailable(app: &AppContext) -> bool {
    matches!(
        BrainsModel::availability(app),
        GazeAvailability::Missing | GazeAvailability::Incompatible { .. }
    )
}

struct GazeStatusWidget;

impl SettingsWidget for GazeStatusWidget {
    type View = BrainsPageView;

    fn search_terms(&self) -> &str {
        "brains gaze not found path executable install"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        is_gaze_unavailable(app)
    }

    fn render(
        &self,
        view: &BrainsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let message = match BrainsModel::availability(app) {
            GazeAvailability::Incompatible { schema_version } => format!(
                "This gaze version is not supported (schema {schema_version}). Update gaze or point to another executable."
            ),
            _ => "gaze not found. Install gaze or enter the path to its executable. Tabs still get their brains file.".to_owned(),
        };
        let input = appearance
            .ui_builder()
            .text_input(view.gaze_path_editor.clone())
            .with_style(UiComponentStyles {
                background: Some(appearance.theme().surface_2().into()),
                ..Default::default()
            })
            .build()
            .finish();
        let column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(8.)
            .with_child(render_sub_header(appearance, "gaze not found", None))
            .with_child(secondary_text(appearance, message))
            .with_child(input)
            .with_child(
                Flex::row()
                    .with_child(render_button(
                        appearance,
                        "Save and retry",
                        ButtonVariant::Accent,
                        view.save_gaze_path_button.clone(),
                        Some(BrainsPageAction::SaveGazePath),
                    ))
                    .finish(),
            );
        Container::new(column.finish())
            .with_margin_bottom(16.)
            .finish()
    }
}

struct BrainListWidget;

impl BrainListWidget {
    fn render_row(
        view: &BrainsPageView,
        brain: &Brain,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Option<Box<dyn Element>> {
        let state = view.brain_rows.get(&brain.name)?;
        let name = BrainName::new(brain.name.as_str()).ok()?;
        let tabs = if app.has_singleton_model::<AgentWorkspaceModel>() {
            AgentWorkspaceModel::as_ref(app).sessions_using_brain(&name)
        } else {
            0
        };
        let mut row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(strong_text(appearance, brain.name.clone()));
        if let Some(title) = brain.title.as_ref().filter(|title| **title != brain.name) {
            row.add_child(secondary_text(appearance, title.clone()));
        }
        row.add_child(secondary_text(appearance, brain_summary(brain, tabs)));
        let theme = appearance.theme();
        let row = row.finish();
        Some(
            Hoverable::new(state.open.clone(), move |hover| {
                let mut container = Container::new(row)
                    .with_horizontal_padding(8.)
                    .with_vertical_padding(COMPACT_ROW_PADDING)
                    .with_border(Border::bottom(1.).with_border_fill(theme.outline()));
                if hover.is_hovered() {
                    container = container.with_background(theme.surface_2());
                }
                container.finish()
            })
            .with_cursor(Cursor::PointingHand)
            .on_click(move |ctx, _, _| {
                ctx.dispatch_typed_action(BrainsPageAction::OpenBrain(name.clone()))
            })
            .finish(),
        )
    }
}

impl SettingsWidget for BrainListWidget {
    type View = BrainsPageView;

    fn search_terms(&self) -> &str {
        "brains brain gaze memory create rename merge delete notes rules tabs search edit move"
    }

    fn render(
        &self,
        view: &BrainsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let mut column = Flex::column().with_cross_axis_alignment(CrossAxisAlignment::Stretch);
        if !app.has_singleton_model::<BrainsModel>() {
            return column.finish();
        }
        let model = BrainsModel::as_ref(app);
        let gaze_available = !is_gaze_unavailable(app);

        match view.form {
            Some(InlineForm::Name) => column.add_child(ChildView::new(&view.name_modal).finish()),
            Some(InlineForm::Picker) => column.add_child(ChildView::new(&view.picker).finish()),
            None => {}
        }

        if view.detail_open {
            column.add_child(ChildView::new(&view.detail).finish());
            return column.finish();
        }

        column.add_child(
            Container::new(secondary_text(
                appearance,
                "Brains are loaded per tab from the tab menu. A tab with no brains loaded has no memory. Open a brain to browse and edit its notes, rules and pending notes.",
            ))
            .with_margin_bottom(12.)
            .finish(),
        );

        let query = view.search_editor.as_ref(app).buffer_text(app);
        let shown = filter_brains(model.brains(), &query);
        let mut toolbar = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(
                Expanded::new(
                    1.,
                    appearance
                        .ui_builder()
                        .text_input(view.search_editor.clone())
                        .with_style(UiComponentStyles {
                            background: Some(appearance.theme().surface_2().into()),
                            ..Default::default()
                        })
                        .build()
                        .finish(),
                )
                .finish(),
            )
            .with_child(secondary_text(
                appearance,
                count_label(shown.len(), model.brains().len()),
            ))
            .with_child(render_button(
                appearance,
                "Create brain",
                ButtonVariant::Accent,
                view.create_button.clone(),
                gaze_available.then_some(BrainsPageAction::OpenCreate),
            ))
            .with_child(render_button(
                appearance,
                "Refresh",
                ButtonVariant::Secondary,
                view.refresh_button.clone(),
                Some(BrainsPageAction::Refresh),
            ));
        if model.is_loading() {
            toolbar.add_child(secondary_text(appearance, "Loading…"));
        }
        column.add_child(
            Container::new(toolbar.finish())
                .with_margin_bottom(8.)
                .finish(),
        );

        if gaze_available && let Some(error) = model.load_error() {
            column.add_child(
                Text::new(
                    error.to_owned(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(appearance.theme().ui_error_color())
                .finish(),
            );
        }

        if model.brains().is_empty() && gaze_available && !model.is_loading() {
            column.add_child(secondary_text(appearance, "No brains yet."));
        } else if shown.is_empty() && !model.brains().is_empty() {
            column.add_child(secondary_text(appearance, "No brains match the search."));
        }
        for brain in shown {
            if let Some(row) = Self::render_row(view, brain, appearance, app) {
                column.add_child(row);
            }
        }
        column.finish()
    }
}

struct DefaultBrainsWidget;

impl SettingsWidget for DefaultBrainsWidget {
    type View = BrainsPageView;

    fn search_terms(&self) -> &str {
        "brains default new tabs panes memory"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        app.has_singleton_model::<BrainsModel>() && !BrainsModel::as_ref(app).brains().is_empty()
    }

    fn render(
        &self,
        view: &BrainsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let defaults = if app.has_singleton_model::<AgentWorkspaceSettings>() {
            parse_brain_list(AgentWorkspaceSettings::as_ref(app).default_brains.value())
        } else {
            Vec::new()
        };
        let mut checkboxes = Wrap::row().with_spacing(16.).with_run_spacing(8.);
        for brain in BrainsModel::as_ref(app).brains() {
            let (Some(state), Ok(name)) = (
                view.brain_rows.get(&brain.name),
                BrainName::new(brain.name.as_str()),
            ) else {
                continue;
            };
            let checked = defaults.contains(&name);
            checkboxes.add_child(
                appearance
                    .ui_builder()
                    .checkbox(state.default_checkbox.clone(), Some(12.))
                    .with_label(appearance.ui_builder().span(brain.name.clone()))
                    .check(checked)
                    .build()
                    .on_click(move |ctx, _, _| {
                        ctx.dispatch_typed_action(BrainsPageAction::ToggleDefault(name.clone()))
                    })
                    .finish(),
            );
        }
        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(8.)
                .with_child(render_sub_header(appearance, "Default brains for new tabs", None))
                .with_child(secondary_text(
                    appearance,
                    "Loaded in every new tab and split. None selected means new tabs have no memory.",
                ))
                .with_child(checkboxes.finish())
                .finish(),
        )
        .with_margin_top(16.)
        .finish()
    }
}

struct PendingNotesWidget;

impl PendingNotesWidget {
    fn render_note(
        view: &BrainsPageView,
        note: &PendingNote,
        appearance: &Appearance,
    ) -> Option<Box<dyn Element>> {
        let state = view.pending_rows.get(&note.id)?;
        let title = note.title.clone().unwrap_or_else(|| note.id.clone());
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(6.)
            .with_child(
                Flex::row()
                    .with_spacing(8.)
                    .with_child(secondary_text(appearance, note.kind.clone()))
                    .with_child(strong_text(appearance, title))
                    .finish(),
            );
        if let Some(snippet) = &note.snippet {
            column.add_child(body_text(appearance, snippet.clone()));
        }
        let mut details: Vec<String> = Vec::new();
        if let Some(source) = pending_source_label(note) {
            details.push(source);
        }
        if !note.suggested_brains.is_empty() {
            details.push(format!("suggested: {}", note.suggested_brains.join(", ")));
        }
        if !details.is_empty() {
            column.add_child(secondary_text(appearance, details.join(" · ")));
        }
        column.add_child(
            Flex::row()
                .with_spacing(8.)
                .with_child(render_button(
                    appearance,
                    "Assign to…",
                    ButtonVariant::Secondary,
                    state.assign.clone(),
                    Some(BrainsPageAction::OpenAssign(note.id.clone())),
                ))
                .with_child(render_button(
                    appearance,
                    "Discard",
                    ButtonVariant::Secondary,
                    state.discard.clone(),
                    Some(BrainsPageAction::Discard(note.id.clone())),
                ))
                .finish(),
        );
        Some(row_container(appearance, column.finish()))
    }
}

impl SettingsWidget for PendingNotesWidget {
    type View = BrainsPageView;

    fn search_terms(&self) -> &str {
        "brains pending notes assign discard harvest"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        !is_gaze_unavailable(app)
    }

    fn render(
        &self,
        view: &BrainsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        if view.detail_open {
            return Flex::column().finish();
        }
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(render_sub_header(appearance, "Pending", None))
            .with_child(secondary_text(
                appearance,
                "Notes captured while several brains were loaded, waiting for a brain.",
            ));
        let notes = if app.has_singleton_model::<BrainsModel>() {
            BrainsModel::as_ref(app).pending()
        } else {
            &[]
        };
        if notes.is_empty() {
            column.add_child(
                Container::new(secondary_text(appearance, "No pending notes."))
                    .with_margin_top(8.)
                    .finish(),
            );
        }
        for note in notes {
            if let Some(row) = Self::render_note(view, note, appearance) {
                column.add_child(row);
            }
        }
        Container::new(column.finish())
            .with_margin_top(16.)
            .finish()
    }
}

struct GazeDaemonWidget;

impl SettingsWidget for GazeDaemonWidget {
    type View = BrainsPageView;

    fn search_terms(&self) -> &str {
        "brains gaze status daemon restart version database p2p peers sync"
    }

    fn should_render(&self, app: &AppContext) -> bool {
        !is_gaze_unavailable(app)
    }

    fn render(
        &self,
        view: &BrainsPageView,
        appearance: &Appearance,
        _app: &AppContext,
    ) -> Box<dyn Element> {
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(6.)
            .with_child(render_sub_header(appearance, "gaze status", None));
        match &view.status {
            StatusState::Unknown => {}
            StatusState::Loading => column.add_child(secondary_text(appearance, "Loading…")),
            StatusState::Loaded(status) => {
                for line in gaze_status::status_lines(status) {
                    column.add_child(body_text(appearance, line));
                }
            }
            StatusState::Unsupported => column.add_child(secondary_text(
                appearance,
                "This gaze version has no status command. Update gaze to see the daemon and P2P status here.",
            )),
            StatusState::Failed(message) => column.add_child(
                Text::new(
                    message.clone(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(appearance.theme().ui_error_color())
                .finish(),
            ),
        }
        column.add_child(
            Flex::row()
                .with_spacing(8.)
                .with_child(render_button(
                    appearance,
                    "Refresh status",
                    ButtonVariant::Secondary,
                    view.status_refresh_button.clone(),
                    (view.status != StatusState::Loading).then_some(BrainsPageAction::RefreshStatus),
                ))
                .with_child(render_button(
                    appearance,
                    if view.restarting {
                        "Restarting…"
                    } else {
                        "Restart daemon"
                    },
                    ButtonVariant::Secondary,
                    view.restart_button.clone(),
                    (cfg!(target_os = "macos") && !view.restarting)
                        .then_some(BrainsPageAction::RestartDaemon),
                ))
                .finish(),
        );
        Container::new(column.finish())
            .with_margin_top(16.)
            .finish()
    }
}

pub fn init_actions_from_parent_view<T: Action + Clone>(
    _app: &mut AppContext,
    _context: &ContextPredicate,
    _builder: fn(SettingsAction) -> T,
) {
}

impl Entity for BrainsPageView {
    type Event = AgentWorkspacePageEvent;
}

impl TypedActionView for BrainsPageView {
    type Action = BrainsPageAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainsPageAction::Refresh => {
                self.update_brains(ctx, |model, ctx| model.refresh_all(ctx))
            }
            BrainsPageAction::OpenCreate => {
                self.form = Some(InlineForm::Name);
                self.name_modal
                    .update(ctx, |modal, ctx| modal.open(BrainNameMode::Create, ctx));
            }
            BrainsPageAction::OpenBrain(brain) => self.open_detail(brain.clone(), ctx),
            BrainsPageAction::RefreshStatus => self.load_status(ctx),
            BrainsPageAction::RestartDaemon => self.restart_daemon(ctx),
            BrainsPageAction::OpenAssign(id) => {
                let Some(note) = BrainsModel::as_ref(ctx)
                    .pending()
                    .iter()
                    .find(|note| &note.id == id)
                    .cloned()
                else {
                    return;
                };
                self.form = Some(InlineForm::Picker);
                let known = Self::known_brains(ctx);
                let suggested: Vec<BrainName> = note
                    .suggested_brains
                    .iter()
                    .filter_map(|name| BrainName::new(name.as_str()).ok())
                    .collect();
                let purpose = BrainPickerPurpose::Assign {
                    label: note.title.clone().unwrap_or_else(|| note.id.clone()),
                    pending_id: note.id,
                };
                self.picker.update(ctx, |picker, ctx| {
                    picker.open(purpose, &known, &suggested, ctx)
                });
            }
            BrainsPageAction::ToggleDefault(brain) => {
                let brain = brain.clone();
                self.update_brains(ctx, move |model, ctx| {
                    let defaults = if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
                        parse_brain_list(AgentWorkspaceSettings::as_ref(ctx).default_brains.value())
                    } else {
                        Vec::new()
                    };
                    model.set_default_brain(&brain, !defaults.contains(&brain), ctx);
                });
            }
            BrainsPageAction::Discard(id) => {
                let id = id.clone();
                self.update_brains(ctx, move |model, ctx| model.discard_pending(id, ctx));
            }
            BrainsPageAction::SaveGazePath => self.save_gaze_path(ctx),
        }
        ctx.notify();
    }
}

impl View for BrainsPageView {
    fn ui_name() -> &'static str {
        "BrainsPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl SettingsPageMeta for BrainsPageView {
    fn section() -> SettingsSection {
        SettingsSection::WorkspaceBrains
    }

    fn on_page_selected(&mut self, _allow_steal_focus: bool, ctx: &mut ViewContext<Self>) {
        self.update_brains(ctx, |model, ctx| {
            model.start(ctx);
            model.refresh_all(ctx);
        });
        self.load_status(ctx);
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

impl From<ViewHandle<BrainsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<BrainsPageView>) -> Self {
        SettingsPageViewHandle::WorkspaceBrains(view_handle)
    }
}

#[cfg(test)]
#[path = "brains_page_tests.rs"]
mod tests;
