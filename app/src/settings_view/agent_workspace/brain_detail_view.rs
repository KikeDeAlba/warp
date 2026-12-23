use std::time::Duration;

use warpui::r#async::Timer;
use warpui::elements::{
    Border, Clipped, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Element, Expanded, Fill, Flex, Hoverable, MouseStateHandle,
    ParentElement, Radius, ScrollbarWidth, Text, Wrap,
};
use warpui::fonts::{Properties, Weight};
use warpui::platform::Cursor;
use warpui::prelude::ChildView;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::{UiComponent, UiComponentStyles};
use warpui::ui_components::segmented_control::{
    LabelConfig, RenderableOptionConfig, SegmentedControl, SegmentedControlEvent,
};
use warpui::{AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle};

use super::brains_page::{filter_brains, render_button};
use crate::agent_workspace::brains::sharing::Sharing;
use crate::agent_workspace::brains::{BrainsModel, error_message};
use crate::agent_workspace::gaze::notes::{self, EDITABLE_KINDS, NoteEdit};
use crate::agent_workspace::gaze::types::{Note, NoteSummary, PendingNote, Rule};
use crate::agent_workspace::gaze::{GazeClient, rules};
use crate::agent_workspace::ids::BrainName;
use crate::appearance::Appearance;
use crate::editor::{
    EditorOptions, EditorView, EnterAction, EnterSettings, Event as EditorEvent,
    PropagateAndNoOpNavigationKeys, SingleLineEditorOptions, TextOptions,
};
use crate::settings_view::editor_text_colors;
use crate::settings_view::settings_page::CONTENT_FONT_SIZE;
use crate::view_components::{Dropdown, DropdownItem, ToastFlavor};

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);
const BODY_MAX_HEIGHT: f32 = 320.;
const EDITOR_MIN_HEIGHT: f32 = 120.;
const EDITOR_MAX_HEIGHT: f32 = 360.;
const SECTION_SPACING: f32 = 8.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailTab {
    Notes,
    Rules,
    Pending,
}

#[derive(Clone, Debug, PartialEq)]
pub enum BrainDetailEvent {
    Back,
    Rename(BrainName),
    Merge(BrainName),
    Changed,
    ShowToast {
        message: String,
        flavor: ToastFlavor,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum BrainDetailAction {
    Back,
    Rename,
    Merge,
    RequestDelete,
    CancelDelete,
    ConfirmDelete { force: bool },
    Retry,
    LoadMore,
    OpenNote(String),
    CloseNote,
    StartEdit,
    CancelEdit,
    SaveEdit,
    SetEditKind(String),
    ToggleEditPin,
    StartMove,
    CancelMove,
    MoveTo(BrainName),
    RequestForget,
    CancelForget,
    ConfirmForget,
    AddRule,
    RemoveRule(String),
    AssignPending(String),
    DiscardPending(String),
    ConfirmSharedWrite,
    CancelSharedWrite,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SharedWrite {
    MoveNote(BrainName),
    AddRule,
    AssignPending(String),
}

impl SharedWrite {
    pub fn destination<'a>(&'a self, current: &'a BrainName) -> &'a BrainName {
        match self {
            SharedWrite::MoveNote(target) => target,
            SharedWrite::AddRule | SharedWrite::AssignPending(_) => current,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PanelMode {
    View,
    Edit,
    Move,
    ConfirmForget,
}

#[derive(Default)]
struct DetailButtons {
    back: MouseStateHandle,
    rename: MouseStateHandle,
    merge: MouseStateHandle,
    delete: MouseStateHandle,
    delete_cancel: MouseStateHandle,
    delete_confirm: MouseStateHandle,
    retry: MouseStateHandle,
    load_more: MouseStateHandle,
    close_note: MouseStateHandle,
    edit: MouseStateHandle,
    save: MouseStateHandle,
    cancel_edit: MouseStateHandle,
    pin: MouseStateHandle,
    move_note: MouseStateHandle,
    cancel_move: MouseStateHandle,
    forget: MouseStateHandle,
    cancel_forget: MouseStateHandle,
    confirm_forget: MouseStateHandle,
    add_rule: MouseStateHandle,
    shared_confirm: MouseStateHandle,
    shared_cancel: MouseStateHandle,
}

pub struct BrainDetailView {
    brain: Option<BrainName>,
    tab: DetailTab,
    tabs: ViewHandle<SegmentedControl<DetailTab>>,
    search_editor: ViewHandle<EditorView>,
    applied_query: String,
    search_generation: u64,
    notes_generation: u64,
    notes: Vec<NoteSummary>,
    notes_total: u64,
    notes_loading: bool,
    notes_error: Option<String>,
    note_rows: Vec<MouseStateHandle>,
    selected_id: Option<String>,
    selected: Option<Note>,
    selected_error: Option<String>,
    panel_mode: PanelMode,
    busy: bool,
    neighbor_rows: Vec<MouseStateHandle>,
    title_editor: ViewHandle<EditorView>,
    body_editor: ViewHandle<EditorView>,
    kind_dropdown: ViewHandle<Dropdown<BrainDetailAction>>,
    edit_kind: String,
    edit_pinned: bool,
    move_search: ViewHandle<EditorView>,
    move_rows: Vec<MouseStateHandle>,
    body_scroll: ClippedScrollStateHandle,
    edit_scroll: ClippedScrollStateHandle,
    rules_generation: u64,
    rules: Vec<Rule>,
    rules_loading: bool,
    rules_error: Option<String>,
    rule_rows: Vec<MouseStateHandle>,
    rule_editor: ViewHandle<EditorView>,
    pending_rows: Vec<(MouseStateHandle, MouseStateHandle)>,
    confirm_brain_delete: bool,
    force_delete: bool,
    shared_write: Option<SharedWrite>,
    buttons: DetailButtons,
}

pub fn merge_page(
    mut existing: Vec<NoteSummary>,
    page: Vec<NoteSummary>,
    offset: usize,
) -> Vec<NoteSummary> {
    existing.truncate(offset);
    for note in page {
        if !existing.iter().any(|known| known.id == note.id) {
            existing.push(note);
        }
    }
    existing
}

pub fn has_more(loaded: usize, total: u64) -> bool {
    (loaded as u64) < total
}

pub fn short_date(timestamp: Option<&str>) -> Option<&str> {
    let timestamp = timestamp?.trim();
    (!timestamp.is_empty()).then(|| timestamp.get(..10).unwrap_or(timestamp))
}

pub fn note_meta_label(note: &NoteSummary) -> String {
    let mut parts = vec![note.kind.clone()];
    if let Some(date) = short_date(note.updated_at.as_deref()) {
        parts.push(date.to_owned());
    }
    if note.pinned {
        parts.push("pinned".to_owned());
    }
    parts.join(" · ")
}

pub fn pending_for_brain<'a>(notes: &'a [PendingNote], brain: &BrainName) -> Vec<&'a PendingNote> {
    let suggested = |note: &PendingNote| {
        note.suggested_brains
            .iter()
            .any(|name| name == brain.as_str())
    };
    let mut ordered: Vec<&PendingNote> = notes.iter().filter(|note| suggested(note)).collect();
    ordered.extend(notes.iter().filter(|note| !suggested(note)));
    ordered
}

pub fn kind_options(current: &str) -> Vec<String> {
    let mut kinds: Vec<String> = EDITABLE_KINDS
        .iter()
        .map(|kind| (*kind).to_owned())
        .collect();
    if !current.is_empty() && !kinds.iter().any(|kind| kind == current) {
        kinds.insert(0, current.to_owned());
    }
    kinds
}

fn grow_states(states: &mut Vec<MouseStateHandle>, len: usize) {
    if states.len() < len {
        states.resize_with(len, MouseStateHandle::default);
    }
}

impl BrainDetailView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        let tabs = ctx.add_typed_action_view(|ctx| {
            SegmentedControl::new(
                vec![DetailTab::Notes, DetailTab::Rules, DetailTab::Pending],
                |tab, is_selected, app| {
                    let theme = Appearance::as_ref(app).theme();
                    Some(RenderableOptionConfig {
                        icon_path: "",
                        icon_color: theme.main_text_color(theme.background()).into(),
                        label: Some(LabelConfig {
                            label: match tab {
                                DetailTab::Notes => "Notes".into(),
                                DetailTab::Rules => "Rules".into(),
                                DetailTab::Pending => "Pending".into(),
                            },
                            width_override: Some(70.),
                            color: if is_selected {
                                theme.accent().into()
                            } else {
                                theme.main_text_color(theme.background()).into()
                            },
                        }),
                        tooltip: None,
                        background: if is_selected {
                            Fill::Solid(theme.surface_3().into())
                        } else {
                            Fill::None
                        },
                    })
                },
                DetailTab::Notes,
                tab_styles(ctx),
            )
        });
        ctx.subscribe_to_view(&tabs, |me, _, event, ctx| {
            let SegmentedControlEvent::OptionSelected(tab) = event;
            me.tab = *tab;
            ctx.notify();
        });

        let search_editor = single_line_editor("Search notes", ctx);
        ctx.subscribe_to_view(&search_editor, |me, _, event, ctx| {
            if let EditorEvent::Edited(_) = event {
                me.schedule_search(ctx);
            }
        });
        let title_editor = single_line_editor("Title", ctx);
        let body_editor = ctx.add_typed_action_view(|ctx| {
            let appearance = Appearance::as_ref(ctx);
            let mut editor = EditorView::new(
                EditorOptions {
                    text: TextOptions {
                        font_size_override: Some(appearance.ui_font_size()),
                        font_family_override: Some(appearance.ui_font_family()),
                        text_colors_override: Some(editor_text_colors(appearance)),
                        ..Default::default()
                    },
                    soft_wrap: true,
                    autogrow: true,
                    propagate_and_no_op_vertical_navigation_keys:
                        PropagateAndNoOpNavigationKeys::Always,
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
            );
            editor.set_placeholder_text("Body", ctx);
            editor
        });
        let kind_dropdown = ctx.add_typed_action_view(|ctx| {
            let mut dropdown = Dropdown::new(ctx);
            dropdown.set_top_bar_max_width(180.);
            dropdown
        });
        let move_search = single_line_editor("Search brains", ctx);
        ctx.subscribe_to_view(&move_search, |_, _, event, ctx| {
            if let EditorEvent::Edited(_) = event {
                ctx.notify();
            }
        });
        let rule_editor = single_line_editor("New rule for this brain", ctx);
        ctx.subscribe_to_view(&rule_editor, |me, _, event, ctx| {
            if let EditorEvent::Enter = event {
                me.request_write(SharedWrite::AddRule, ctx);
                ctx.notify();
            }
        });

        if ctx.has_singleton_model::<BrainsModel>() {
            ctx.subscribe_to_model(&BrainsModel::handle(ctx), |me, _, _, ctx| {
                me.sync_model_rows(ctx);
                ctx.notify();
            });
        }

        Self {
            brain: None,
            tab: DetailTab::Notes,
            tabs,
            search_editor,
            applied_query: String::new(),
            search_generation: 0,
            notes_generation: 0,
            notes: Vec::new(),
            notes_total: 0,
            notes_loading: false,
            notes_error: None,
            note_rows: Vec::new(),
            selected_id: None,
            selected: None,
            selected_error: None,
            panel_mode: PanelMode::View,
            busy: false,
            neighbor_rows: Vec::new(),
            title_editor,
            body_editor,
            kind_dropdown,
            edit_kind: String::new(),
            edit_pinned: false,
            move_search,
            move_rows: Vec::new(),
            body_scroll: ClippedScrollStateHandle::default(),
            edit_scroll: ClippedScrollStateHandle::default(),
            rules_generation: 0,
            rules: Vec::new(),
            rules_loading: false,
            rules_error: None,
            rule_rows: Vec::new(),
            rule_editor,
            pending_rows: Vec::new(),
            confirm_brain_delete: false,
            force_delete: false,
            shared_write: None,
            buttons: DetailButtons::default(),
        }
    }

    pub fn brain(&self) -> Option<&BrainName> {
        self.brain.as_ref()
    }

    pub fn open(&mut self, brain: BrainName, ctx: &mut ViewContext<Self>) {
        self.brain = Some(brain);
        self.tab = DetailTab::Notes;
        self.tabs.update(ctx, |tabs, ctx| {
            tabs.set_selected_option(DetailTab::Notes, ctx)
        });
        self.applied_query.clear();
        self.search_generation += 1;
        self.search_editor
            .update(ctx, |editor, ctx| editor.clear_buffer(ctx));
        self.notes.clear();
        self.notes_total = 0;
        self.notes_error = None;
        self.close_note();
        self.confirm_brain_delete = false;
        self.force_delete = false;
        self.shared_write = None;
        self.rules.clear();
        self.rules_error = None;
        self.sync_model_rows(ctx);
        self.load_notes(0, ctx);
        self.load_rules(ctx);
        ctx.notify();
    }

    pub fn offer_force_delete(&mut self, ctx: &mut ViewContext<Self>) {
        self.confirm_brain_delete = true;
        self.force_delete = true;
        ctx.notify();
    }

    pub fn reload(&mut self, ctx: &mut ViewContext<Self>) {
        self.load_notes(0, ctx);
        self.load_rules(ctx);
    }

    fn close_note(&mut self) {
        self.selected_id = None;
        self.selected = None;
        self.selected_error = None;
        self.panel_mode = PanelMode::View;
        self.busy = false;
    }

    fn client(ctx: &AppContext) -> Option<GazeClient> {
        ctx.has_singleton_model::<GazeClient>()
            .then(|| GazeClient::as_ref(ctx).clone())
    }

    fn toast(&self, message: impl Into<String>, flavor: ToastFlavor, ctx: &mut ViewContext<Self>) {
        ctx.emit(BrainDetailEvent::ShowToast {
            message: message.into(),
            flavor,
        });
    }

    fn sync_model_rows(&mut self, ctx: &AppContext) {
        if !ctx.has_singleton_model::<BrainsModel>() {
            return;
        }
        let model = BrainsModel::as_ref(ctx);
        let pending = model.pending().len();
        if self.pending_rows.len() < pending {
            self.pending_rows.resize_with(pending, Default::default);
        }
        grow_states(&mut self.move_rows, model.brains().len());
    }

    fn schedule_search(&mut self, ctx: &mut ViewContext<Self>) {
        let query = self
            .search_editor
            .as_ref(ctx)
            .buffer_text(ctx)
            .trim()
            .to_owned();
        self.search_generation += 1;
        if query == self.applied_query {
            return;
        }
        let generation = self.search_generation;
        ctx.spawn(Timer::after(SEARCH_DEBOUNCE), move |me, _, ctx| {
            if me.search_generation != generation {
                return;
            }
            me.applied_query = query;
            me.load_notes(0, ctx);
        });
    }

    fn load_notes(&mut self, offset: usize, ctx: &mut ViewContext<Self>) {
        let (Some(brain), Some(client)) = (self.brain.clone(), Self::client(ctx)) else {
            return;
        };
        self.notes_generation += 1;
        let generation = self.notes_generation;
        self.notes_loading = true;
        let future = notes::notes_ls(&client, &brain, &self.applied_query, offset, ctx);
        ctx.spawn(future, move |me, result, ctx| {
            if me.notes_generation != generation {
                return;
            }
            me.notes_loading = false;
            match result {
                Ok(page) => {
                    me.notes_error = None;
                    me.notes = merge_page(std::mem::take(&mut me.notes), page.notes, offset);
                    me.notes_total = page.total;
                    grow_states(&mut me.note_rows, me.notes.len());
                }
                Err(err) => me.notes_error = Some(error_message(&err)),
            }
            ctx.notify();
        });
        ctx.notify();
    }

    fn load_rules(&mut self, ctx: &mut ViewContext<Self>) {
        let (Some(brain), Some(client)) = (self.brain.clone(), Self::client(ctx)) else {
            return;
        };
        self.rules_generation += 1;
        let generation = self.rules_generation;
        self.rules_loading = true;
        let future = rules::rule_ls(&client, &brain, ctx);
        ctx.spawn(future, move |me, result, ctx| {
            if me.rules_generation != generation {
                return;
            }
            me.rules_loading = false;
            match result {
                Ok(rules) => {
                    me.rules_error = None;
                    me.rules = rules;
                    grow_states(&mut me.rule_rows, me.rules.len());
                }
                Err(err) => me.rules_error = Some(error_message(&err)),
            }
            ctx.notify();
        });
    }

    fn open_note(&mut self, id: String, ctx: &mut ViewContext<Self>) {
        let Some(client) = Self::client(ctx) else {
            return;
        };
        if self.selected_id.as_deref() == Some(id.as_str()) && self.panel_mode == PanelMode::View {
            self.close_note();
            return;
        }
        self.close_note();
        self.selected_id = Some(id.clone());
        let future = notes::note_show(&client, &id, ctx);
        ctx.spawn(future, move |me, result, ctx| {
            if me.selected_id.as_deref() != Some(id.as_str()) {
                return;
            }
            match result {
                Ok(note) => {
                    grow_states(&mut me.neighbor_rows, note.neighbors.len());
                    me.selected = Some(note);
                }
                Err(err) => me.selected_error = Some(error_message(&err)),
            }
            ctx.notify();
        });
    }

    fn start_edit(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(note) = self.selected.clone() else {
            return;
        };
        self.title_editor
            .update(ctx, |editor, ctx| editor.set_buffer_text(&note.title, ctx));
        self.body_editor
            .update(ctx, |editor, ctx| editor.set_buffer_text(&note.body, ctx));
        self.edit_kind = note.kind.clone();
        self.edit_pinned = note.pinned;
        let items = kind_options(&note.kind)
            .into_iter()
            .map(|kind| DropdownItem::new(kind.clone(), BrainDetailAction::SetEditKind(kind)))
            .collect();
        self.kind_dropdown.update(ctx, |dropdown, ctx| {
            dropdown.set_items(items, ctx);
            dropdown.set_selected_by_action(BrainDetailAction::SetEditKind(note.kind.clone()), ctx);
        });
        self.panel_mode = PanelMode::Edit;
        ctx.focus(&self.title_editor);
    }

    fn save_edit(&mut self, ctx: &mut ViewContext<Self>) {
        let (Some(note), Some(client)) = (self.selected.clone(), Self::client(ctx)) else {
            return;
        };
        let title = self.title_editor.as_ref(ctx).buffer_text(ctx);
        let body = self.body_editor.as_ref(ctx).buffer_text(ctx);
        let cleared = NoteEdit::cleared_fields(&note, &title, &body);
        if !cleared.is_empty() {
            self.toast(
                format!(
                    "The note's {} cannot be empty; restore it or cancel the edit",
                    cleared.join(" and ")
                ),
                ToastFlavor::Error,
                ctx,
            );
            return;
        }
        let edit = NoteEdit::diff(&note, &title, &self.edit_kind, self.edit_pinned, &body);
        if edit.is_empty() {
            self.panel_mode = PanelMode::View;
            self.toast("No changes to save", ToastFlavor::Default, ctx);
            return;
        }
        self.busy = true;
        let future = notes::note_edit(&client, &note.id, edit, ctx);
        ctx.spawn(future, move |me, result, ctx| {
            me.busy = false;
            match result {
                Ok(edited) => {
                    let edited = notes::keep_neighbors(&note, edited);
                    if let Some(row) = me.notes.iter_mut().find(|row| row.id == edited.id) {
                        row.title = edited.title.clone();
                        row.kind = edited.kind.clone();
                        row.pinned = edited.pinned;
                        row.updated_at = edited.updated_at.clone();
                    }
                    grow_states(&mut me.neighbor_rows, edited.neighbors.len());
                    if me.selected_id.as_deref() == Some(edited.id.as_str()) {
                        me.selected = Some(edited);
                        me.panel_mode = PanelMode::View;
                    }
                    me.toast("Note saved", ToastFlavor::Success, ctx);
                }
                Err(err) => me.toast(error_message(&err), ToastFlavor::Error, ctx),
            }
            ctx.notify();
        });
    }

    fn start_move(&mut self, ctx: &mut ViewContext<Self>) {
        self.move_search
            .update(ctx, |editor, ctx| editor.clear_buffer(ctx));
        self.sync_model_rows(ctx);
        self.shared_write = None;
        self.panel_mode = PanelMode::Move;
        self.update_brains(ctx, |model, ctx| model.refresh_sharing(ctx));
        ctx.focus(&self.move_search);
    }

    fn remove_note_from_list(&mut self, id: &str) {
        let before = self.notes.len();
        self.notes.retain(|note| note.id != id);
        if self.notes.len() < before {
            self.notes_total = self.notes_total.saturating_sub(1);
        }
        if self.selected_id.as_deref() == Some(id) {
            self.close_note();
        }
    }

    fn move_note(&mut self, target: BrainName, ctx: &mut ViewContext<Self>) {
        let (Some(id), Some(client)) = (self.selected_id.clone(), Self::client(ctx)) else {
            return;
        };
        self.busy = true;
        let future = notes::note_move(&client, &id, &target, ctx);
        ctx.spawn(future, move |me, result, ctx| {
            me.busy = false;
            match result {
                Ok(moved) => {
                    me.remove_note_from_list(&moved.id);
                    me.toast(
                        format!("Moved the note to {}", moved.project),
                        ToastFlavor::Success,
                        ctx,
                    );
                    ctx.emit(BrainDetailEvent::Changed);
                }
                Err(err) => me.toast(error_message(&err), ToastFlavor::Error, ctx),
            }
            ctx.notify();
        });
    }

    fn forget_note(&mut self, ctx: &mut ViewContext<Self>) {
        let (Some(id), Some(client)) = (self.selected_id.clone(), Self::client(ctx)) else {
            return;
        };
        self.busy = true;
        let future = notes::note_forget(&client, &id, ctx);
        ctx.spawn(future, move |me, result, ctx| {
            me.busy = false;
            match result {
                Ok(removal) => {
                    me.remove_note_from_list(&removal.id);
                    me.toast("Note deleted", ToastFlavor::Success, ctx);
                    ctx.emit(BrainDetailEvent::Changed);
                }
                Err(err) => me.toast(error_message(&err), ToastFlavor::Error, ctx),
            }
            ctx.notify();
        });
    }

    fn add_rule(&mut self, ctx: &mut ViewContext<Self>) {
        let (Some(brain), Some(client)) = (self.brain.clone(), Self::client(ctx)) else {
            return;
        };
        let text = self.rule_editor.as_ref(ctx).buffer_text(ctx);
        if text.trim().is_empty() {
            return;
        }
        let future = rules::rule_add(&client, &brain, &text, ctx);
        ctx.spawn(future, |me, result, ctx| {
            match result {
                Ok(_) => {
                    me.rule_editor
                        .update(ctx, |editor, ctx| editor.clear_buffer(ctx));
                    me.toast("Rule added", ToastFlavor::Success, ctx);
                    me.load_rules(ctx);
                    ctx.emit(BrainDetailEvent::Changed);
                }
                Err(err) => me.toast(error_message(&err), ToastFlavor::Error, ctx),
            }
            ctx.notify();
        });
    }

    fn remove_rule(&mut self, id: String, ctx: &mut ViewContext<Self>) {
        let Some(client) = Self::client(ctx) else {
            return;
        };
        let future = rules::rule_rm(&client, &id, ctx);
        ctx.spawn(future, |me, result, ctx| {
            match result {
                Ok(removal) => {
                    me.rules.retain(|rule| rule.id != removal.id);
                    me.toast("Rule deleted", ToastFlavor::Success, ctx);
                    me.load_rules(ctx);
                    ctx.emit(BrainDetailEvent::Changed);
                }
                Err(err) => me.toast(error_message(&err), ToastFlavor::Error, ctx),
            }
            ctx.notify();
        });
    }

    fn sharing(&self, brain: &BrainName, ctx: &AppContext) -> Sharing {
        if ctx.has_singleton_model::<BrainsModel>() {
            BrainsModel::as_ref(ctx).sharing(brain.as_str())
        } else {
            Sharing::Unknown
        }
    }

    fn request_write(&mut self, write: SharedWrite, ctx: &mut ViewContext<Self>) {
        let Some(current) = self.brain.clone() else {
            return;
        };
        if self
            .sharing(write.destination(&current), ctx)
            .needs_consent()
        {
            self.shared_write = Some(write);
            return;
        }
        self.shared_write = None;
        self.run_write(write, ctx);
    }

    fn run_write(&mut self, write: SharedWrite, ctx: &mut ViewContext<Self>) {
        match write {
            SharedWrite::MoveNote(target) => self.move_note(target, ctx),
            SharedWrite::AddRule => self.add_rule(ctx),
            SharedWrite::AssignPending(id) => {
                if let Some(brain) = self.brain.clone() {
                    self.update_brains(ctx, move |model, ctx| model.assign_pending(id, brain, ctx));
                }
            }
        }
    }

    fn render_shared_consent(
        &self,
        write: &SharedWrite,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Option<Box<dyn Element>> {
        let current = self.brain.as_ref()?;
        if self.shared_write.as_ref() != Some(write) {
            return None;
        }
        let destination = write.destination(current);
        let message = self
            .sharing(destination, app)
            .consent_message(destination.as_str())?;
        let label = match write {
            SharedWrite::MoveNote(_) => "Move anyway",
            SharedWrite::AddRule => "Add rule anyway",
            SharedWrite::AssignPending(_) => "Assign anyway",
        };
        Some(boxed(
            appearance,
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(SECTION_SPACING)
                .with_child(text(appearance, message))
                .with_child(
                    Flex::row()
                        .with_spacing(SECTION_SPACING)
                        .with_child(render_button(
                            appearance,
                            label,
                            ButtonVariant::Accent,
                            self.buttons.shared_confirm.clone(),
                            (!self.busy).then_some(BrainDetailAction::ConfirmSharedWrite),
                        ))
                        .with_child(render_button(
                            appearance,
                            "Cancel",
                            ButtonVariant::Secondary,
                            self.buttons.shared_cancel.clone(),
                            Some(BrainDetailAction::CancelSharedWrite),
                        ))
                        .finish(),
                )
                .finish(),
        ))
    }

    fn update_brains(
        &self,
        ctx: &mut ViewContext<Self>,
        update: impl FnOnce(&mut BrainsModel, &mut warpui::ModelContext<BrainsModel>),
    ) {
        if ctx.has_singleton_model::<BrainsModel>() {
            BrainsModel::handle(ctx).update(ctx, update);
        }
    }
}

fn single_line_editor(
    placeholder: &'static str,
    ctx: &mut ViewContext<BrainDetailView>,
) -> ViewHandle<EditorView> {
    ctx.add_typed_action_view(move |ctx| {
        let appearance = Appearance::as_ref(ctx);
        let options = SingleLineEditorOptions {
            text: TextOptions {
                font_size_override: Some(appearance.ui_font_size()),
                font_family_override: Some(appearance.ui_font_family()),
                text_colors_override: Some(editor_text_colors(appearance)),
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

fn tab_styles(app: &AppContext) -> UiComponentStyles {
    let appearance = Appearance::as_ref(app);
    let theme = appearance.theme();
    UiComponentStyles {
        font_family_id: Some(appearance.ui_font_family()),
        font_size: Some(appearance.ui_font_size()),
        border_radius: Some(CornerRadius::with_all(Radius::Pixels(4.))),
        border_width: Some(1.),
        border_color: Some(Fill::Solid(theme.surface_3().into())),
        background: Some(Fill::Solid(theme.background().into())),
        height: Some(24.),
        ..Default::default()
    }
}

fn text(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_color(appearance.theme().active_ui_text_color().into())
    .finish()
}

fn secondary(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_color(appearance.theme().nonactive_ui_text_color().into())
    .finish()
}

fn strong(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_style(Properties::default().weight(Weight::Bold))
    .with_color(appearance.theme().active_ui_text_color().into())
    .finish()
}

fn error_text(appearance: &Appearance, content: impl Into<String>) -> Box<dyn Element> {
    Text::new(
        content.into(),
        appearance.ui_font_family(),
        CONTENT_FONT_SIZE,
    )
    .with_color(appearance.theme().ui_error_color())
    .finish()
}

fn input(appearance: &Appearance, editor: &ViewHandle<EditorView>) -> Box<dyn Element> {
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

fn boxed(appearance: &Appearance, child: Box<dyn Element>) -> Box<dyn Element> {
    Container::new(child)
        .with_uniform_padding(10.)
        .with_border(Border::all(1.).with_border_fill(appearance.theme().outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
        .finish()
}

fn clickable_row(
    appearance: &Appearance,
    state: MouseStateHandle,
    selected: bool,
    child: Box<dyn Element>,
    action: BrainDetailAction,
) -> Box<dyn Element> {
    let theme = appearance.theme();
    Hoverable::new(state, move |hover| {
        let mut container = Container::new(child)
            .with_horizontal_padding(8.)
            .with_vertical_padding(6.)
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)));
        if selected || hover.is_hovered() {
            container = container.with_background(theme.surface_2());
        }
        container.finish()
    })
    .with_cursor(Cursor::PointingHand)
    .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
    .finish()
}

impl BrainDetailView {
    fn render_header(
        &self,
        brain: &BrainName,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let known = app
            .has_singleton_model::<BrainsModel>()
            .then(|| {
                BrainsModel::as_ref(app)
                    .brains()
                    .iter()
                    .find(|known| known.name == brain.as_str())
                    .cloned()
            })
            .flatten();
        let mut title_row = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(SECTION_SPACING)
            .with_child(render_button(
                appearance,
                "‹ Back",
                ButtonVariant::Secondary,
                self.buttons.back.clone(),
                Some(BrainDetailAction::Back),
            ))
            .with_child(strong(appearance, brain.to_string()));
        if let Some(title) = known
            .as_ref()
            .and_then(|known| known.title.clone())
            .filter(|title| title != brain.as_str())
        {
            title_row.add_child(secondary(appearance, title));
        }
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(title_row.finish());

        if self.confirm_brain_delete {
            let has_content = self.force_delete
                || known
                    .as_ref()
                    .is_some_and(|known| known.notes > 0 || known.rules > 0);
            let prompt = match &known {
                Some(known) if has_content => format!(
                    "Delete {brain}? Its {} notes and {} rules are deleted too.",
                    known.notes, known.rules
                ),
                _ => format!("Delete {brain}?"),
            };
            column.add_child(text(appearance, prompt));
            column.add_child(
                Flex::row()
                    .with_spacing(SECTION_SPACING)
                    .with_child(render_button(
                        appearance,
                        "Cancel",
                        ButtonVariant::Secondary,
                        self.buttons.delete_cancel.clone(),
                        Some(BrainDetailAction::CancelDelete),
                    ))
                    .with_child(render_button(
                        appearance,
                        if has_content {
                            "Delete with notes"
                        } else {
                            "Delete"
                        },
                        ButtonVariant::Error,
                        self.buttons.delete_confirm.clone(),
                        Some(BrainDetailAction::ConfirmDelete { force: has_content }),
                    ))
                    .finish(),
            );
        } else {
            column.add_child(
                Flex::row()
                    .with_spacing(SECTION_SPACING)
                    .with_child(render_button(
                        appearance,
                        "Rename",
                        ButtonVariant::Secondary,
                        self.buttons.rename.clone(),
                        Some(BrainDetailAction::Rename),
                    ))
                    .with_child(render_button(
                        appearance,
                        "Merge into…",
                        ButtonVariant::Secondary,
                        self.buttons.merge.clone(),
                        Some(BrainDetailAction::Merge),
                    ))
                    .with_child(render_button(
                        appearance,
                        "Delete",
                        ButtonVariant::Secondary,
                        self.buttons.delete.clone(),
                        Some(BrainDetailAction::RequestDelete),
                    ))
                    .finish(),
            );
        }
        column.finish()
    }

    fn render_notes(&self, appearance: &Appearance, app: &AppContext) -> Box<dyn Element> {
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(4.)
            .with_child(input(appearance, &self.search_editor));

        let mut status = format!("{} of {} notes", self.notes.len(), self.notes_total);
        if self.notes_loading {
            status.push_str(" · Loading…");
        }
        column.add_child(secondary(appearance, status));

        if let Some(error) = &self.notes_error {
            column.add_child(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_spacing(SECTION_SPACING)
                    .with_child(error_text(appearance, error.clone()))
                    .with_child(render_button(
                        appearance,
                        "Retry",
                        ButtonVariant::Secondary,
                        self.buttons.retry.clone(),
                        Some(BrainDetailAction::Retry),
                    ))
                    .finish(),
            );
        }

        let selected_in_list = self
            .selected_id
            .as_ref()
            .is_some_and(|id| self.notes.iter().any(|note| &note.id == id));
        if self.selected_id.is_some() && !selected_in_list {
            column.add_child(self.render_panel(appearance, app));
        }

        if self.notes.is_empty() && !self.notes_loading && self.notes_error.is_none() {
            let empty = if self.applied_query.is_empty() {
                "This brain has no notes."
            } else {
                "No notes match the search."
            };
            column.add_child(secondary(appearance, empty));
        }

        for (note, state) in self.notes.iter().zip(&self.note_rows) {
            let selected = self.selected_id.as_deref() == Some(note.id.as_str());
            let title = if note.title.is_empty() {
                note.id.clone()
            } else {
                note.title.clone()
            };
            let row = Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_spacing(SECTION_SPACING)
                .with_child(text(appearance, title))
                .with_child(secondary(appearance, note_meta_label(note)))
                .finish();
            column.add_child(clickable_row(
                appearance,
                state.clone(),
                selected,
                row,
                BrainDetailAction::OpenNote(note.id.clone()),
            ));
            if selected {
                column.add_child(self.render_panel(appearance, app));
            }
        }

        if has_more(self.notes.len(), self.notes_total) {
            column.add_child(
                Container::new(
                    Flex::row()
                        .with_child(render_button(
                            appearance,
                            "Load more",
                            ButtonVariant::Secondary,
                            self.buttons.load_more.clone(),
                            (!self.notes_loading).then_some(BrainDetailAction::LoadMore),
                        ))
                        .finish(),
                )
                .with_margin_top(SECTION_SPACING)
                .finish(),
            );
        }
        column.finish()
    }

    fn render_panel(&self, appearance: &Appearance, app: &AppContext) -> Box<dyn Element> {
        let content = match (&self.selected, &self.selected_error) {
            (_, Some(error)) => error_text(appearance, error.clone()),
            (None, None) => secondary(appearance, "Loading…"),
            (Some(note), None) => match self.panel_mode {
                PanelMode::View => self.render_note_view(note, appearance),
                PanelMode::Edit => self.render_note_edit(appearance),
                PanelMode::Move => self.render_note_move(note, appearance, app),
                PanelMode::ConfirmForget => self.render_note_forget(note, appearance),
            },
        };
        Container::new(boxed(appearance, content))
            .with_margin_top(4.)
            .with_margin_bottom(SECTION_SPACING)
            .finish()
    }

    fn render_note_view(&self, note: &Note, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let mut meta = vec![note.kind.clone(), note.project.clone()];
        if let Some(date) = short_date(note.updated_at.as_deref()) {
            meta.push(format!("updated {date}"));
        }
        if note.pinned {
            meta.push("pinned".to_owned());
        }
        let body = ConstrainedBox::new(
            ClippedScrollable::vertical(
                self.body_scroll.clone(),
                Text::new(
                    note.body.clone(),
                    appearance.ui_font_family(),
                    CONTENT_FONT_SIZE,
                )
                .with_color(theme.active_ui_text_color().into())
                .with_selectable(true)
                .finish(),
                ScrollbarWidth::Auto,
                theme.nonactive_ui_detail().into(),
                theme.active_ui_detail().into(),
                Fill::None,
            )
            .finish(),
        )
        .with_max_height(BODY_MAX_HEIGHT)
        .finish();

        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(strong(appearance, note.title.clone()))
            .with_child(secondary(appearance, meta.join(" · ")))
            .with_child(body);

        if !note.neighbors.is_empty() {
            column.add_child(secondary(appearance, "Related notes"));
            for (neighbor, state) in note.neighbors.iter().zip(&self.neighbor_rows) {
                let row = Flex::row()
                    .with_spacing(SECTION_SPACING)
                    .with_child(text(appearance, neighbor.title.clone()))
                    .with_child(secondary(
                        appearance,
                        format!("{} · {}", neighbor.kind, neighbor.edge_kind),
                    ))
                    .finish();
                column.add_child(clickable_row(
                    appearance,
                    state.clone(),
                    false,
                    row,
                    BrainDetailAction::OpenNote(neighbor.id.clone()),
                ));
            }
        }

        let enabled = !self.busy;
        column.add_child(
            Flex::row()
                .with_spacing(SECTION_SPACING)
                .with_child(render_button(
                    appearance,
                    "Edit",
                    ButtonVariant::Secondary,
                    self.buttons.edit.clone(),
                    enabled.then_some(BrainDetailAction::StartEdit),
                ))
                .with_child(render_button(
                    appearance,
                    "Move to…",
                    ButtonVariant::Secondary,
                    self.buttons.move_note.clone(),
                    enabled.then_some(BrainDetailAction::StartMove),
                ))
                .with_child(render_button(
                    appearance,
                    "Delete",
                    ButtonVariant::Secondary,
                    self.buttons.forget.clone(),
                    enabled.then_some(BrainDetailAction::RequestForget),
                ))
                .with_child(render_button(
                    appearance,
                    "Close",
                    ButtonVariant::Secondary,
                    self.buttons.close_note.clone(),
                    Some(BrainDetailAction::CloseNote),
                ))
                .finish(),
        );
        column.finish()
    }

    fn render_note_edit(&self, appearance: &Appearance) -> Box<dyn Element> {
        let theme = appearance.theme();
        let body = ConstrainedBox::new(
            Container::new(
                ClippedScrollable::vertical(
                    self.edit_scroll.clone(),
                    ConstrainedBox::new(ChildView::new(&self.body_editor).finish())
                        .with_min_height(EDITOR_MIN_HEIGHT)
                        .finish(),
                    ScrollbarWidth::Auto,
                    theme.nonactive_ui_detail().into(),
                    theme.active_ui_detail().into(),
                    Fill::None,
                )
                .finish(),
            )
            .with_background(theme.surface_2())
            .with_border(Border::all(1.).with_border_fill(theme.outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
            .with_horizontal_padding(8.)
            .with_vertical_padding(6.)
            .finish(),
        )
        .with_max_height(EDITOR_MAX_HEIGHT)
        .finish();

        let pin = appearance
            .ui_builder()
            .checkbox(self.buttons.pin.clone(), Some(12.))
            .with_label(appearance.ui_builder().span("Pinned".to_owned()))
            .check(self.edit_pinned)
            .build()
            .on_click(|ctx, _, _| ctx.dispatch_typed_action(BrainDetailAction::ToggleEditPin))
            .finish();

        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(secondary(appearance, "Title"))
            .with_child(input(appearance, &self.title_editor))
            .with_child(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_spacing(16.)
                    .with_child(secondary(appearance, "Kind"))
                    .with_child(ChildView::new(&self.kind_dropdown).finish())
                    .with_child(pin)
                    .finish(),
            )
            .with_child(secondary(appearance, "Body"))
            .with_child(Clipped::new(body).finish())
            .with_child(
                Flex::row()
                    .with_spacing(SECTION_SPACING)
                    .with_child(render_button(
                        appearance,
                        if self.busy { "Saving…" } else { "Save" },
                        ButtonVariant::Accent,
                        self.buttons.save.clone(),
                        (!self.busy).then_some(BrainDetailAction::SaveEdit),
                    ))
                    .with_child(render_button(
                        appearance,
                        "Cancel",
                        ButtonVariant::Secondary,
                        self.buttons.cancel_edit.clone(),
                        Some(BrainDetailAction::CancelEdit),
                    ))
                    .finish(),
            )
            .finish()
    }

    fn render_note_move(
        &self,
        note: &Note,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let query = self.move_search.as_ref(app).buffer_text(app);
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(text(appearance, format!("Move \"{}\" to…", note.title)))
            .with_child(input(appearance, &self.move_search));
        let brains = if app.has_singleton_model::<BrainsModel>() {
            BrainsModel::as_ref(app).brains()
        } else {
            &[]
        };
        let options: Vec<BrainName> = filter_brains(brains, &query)
            .into_iter()
            .filter_map(|brain| BrainName::new(brain.name.as_str()).ok())
            .filter(|brain| Some(brain) != self.brain.as_ref())
            .collect();
        if options.is_empty() {
            column.add_child(secondary(appearance, "No other brains match."));
        } else {
            let mut wrap = Wrap::row().with_spacing(6.).with_run_spacing(6.);
            for (brain, state) in options.into_iter().zip(&self.move_rows) {
                let label = self.sharing(&brain, app).destination_label(brain.as_str());
                let variant = if self.shared_write == Some(SharedWrite::MoveNote(brain.clone())) {
                    ButtonVariant::Accent
                } else {
                    ButtonVariant::Secondary
                };
                wrap.add_child(render_button(
                    appearance,
                    &label,
                    variant,
                    state.clone(),
                    (!self.busy).then(|| BrainDetailAction::MoveTo(brain.clone())),
                ));
            }
            column.add_child(wrap.finish());
        }
        if let Some(write @ SharedWrite::MoveNote(_)) = &self.shared_write
            && let Some(consent) = self.render_shared_consent(write, appearance, app)
        {
            column.add_child(consent);
        }
        column.add_child(
            Flex::row()
                .with_child(render_button(
                    appearance,
                    "Cancel",
                    ButtonVariant::Secondary,
                    self.buttons.cancel_move.clone(),
                    Some(BrainDetailAction::CancelMove),
                ))
                .finish(),
        );
        column.finish()
    }

    fn render_note_forget(&self, note: &Note, appearance: &Appearance) -> Box<dyn Element> {
        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(text(
                appearance,
                format!("Delete \"{}\"? This cannot be undone.", note.title),
            ))
            .with_child(
                Flex::row()
                    .with_spacing(SECTION_SPACING)
                    .with_child(render_button(
                        appearance,
                        "Cancel",
                        ButtonVariant::Secondary,
                        self.buttons.cancel_forget.clone(),
                        Some(BrainDetailAction::CancelForget),
                    ))
                    .with_child(render_button(
                        appearance,
                        "Delete",
                        ButtonVariant::Error,
                        self.buttons.confirm_forget.clone(),
                        (!self.busy).then_some(BrainDetailAction::ConfirmForget),
                    ))
                    .finish(),
            )
            .finish()
    }

    fn render_rules(&self, appearance: &Appearance, app: &AppContext) -> Box<dyn Element> {
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(
                Flex::row()
                    .with_cross_axis_alignment(CrossAxisAlignment::Center)
                    .with_spacing(SECTION_SPACING)
                    .with_child(Expanded::new(1., input(appearance, &self.rule_editor)).finish())
                    .with_child(render_button(
                        appearance,
                        "Add rule",
                        ButtonVariant::Accent,
                        self.buttons.add_rule.clone(),
                        Some(BrainDetailAction::AddRule),
                    ))
                    .finish(),
            );
        if let Some(consent) = self.render_shared_consent(&SharedWrite::AddRule, appearance, app) {
            column.add_child(consent);
        }
        if self.rules_loading {
            column.add_child(secondary(appearance, "Loading…"));
        }
        if let Some(error) = &self.rules_error {
            column.add_child(error_text(appearance, error.clone()));
        }
        if self.rules.is_empty() && !self.rules_loading && self.rules_error.is_none() {
            column.add_child(secondary(appearance, "This brain has no rules."));
        }
        for (rule, state) in self.rules.iter().zip(&self.rule_rows) {
            let mut details = Vec::new();
            if rule.pinned {
                details.push("pinned".to_owned());
            }
            if let Some(until) = short_date(rule.until.as_deref()) {
                details.push(format!("until {until}"));
            }
            let mut text_column = Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(2.)
                .with_child(text(appearance, rule.text.clone()));
            if !details.is_empty() {
                text_column.add_child(secondary(appearance, details.join(" · ")));
            }
            column.add_child(
                Container::new(
                    Flex::row()
                        .with_cross_axis_alignment(CrossAxisAlignment::Center)
                        .with_spacing(SECTION_SPACING)
                        .with_child(Expanded::new(1., text_column.finish()).finish())
                        .with_child(render_button(
                            appearance,
                            "Delete",
                            ButtonVariant::Secondary,
                            state.clone(),
                            Some(BrainDetailAction::RemoveRule(rule.id.clone())),
                        ))
                        .finish(),
                )
                .with_vertical_padding(6.)
                .with_border(Border::bottom(1.).with_border_fill(appearance.theme().outline()))
                .finish(),
            );
        }
        column.finish()
    }

    fn render_pending(
        &self,
        brain: &BrainName,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(SECTION_SPACING)
            .with_child(secondary(
                appearance,
                format!("Notes waiting for a brain. Assign saves them in {brain}; notes suggested for {brain} come first."),
            ));
        let notes = if app.has_singleton_model::<BrainsModel>() {
            BrainsModel::as_ref(app).pending()
        } else {
            &[]
        };
        let ordered = pending_for_brain(notes, brain);
        if ordered.is_empty() {
            column.add_child(secondary(appearance, "No pending notes."));
        }
        for (note, (assign, discard)) in ordered.into_iter().zip(&self.pending_rows) {
            let title = note.title.clone().unwrap_or_else(|| note.id.clone());
            let mut note_column = Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(4.)
                .with_child(
                    Flex::row()
                        .with_spacing(SECTION_SPACING)
                        .with_child(secondary(appearance, note.kind.clone()))
                        .with_child(strong(appearance, title))
                        .finish(),
                );
            if let Some(snippet) = &note.snippet {
                note_column.add_child(text(appearance, snippet.clone()));
            }
            if !note.suggested_brains.is_empty() {
                note_column.add_child(secondary(
                    appearance,
                    format!("suggested: {}", note.suggested_brains.join(", ")),
                ));
            }
            note_column.add_child(
                Flex::row()
                    .with_spacing(SECTION_SPACING)
                    .with_child(render_button(
                        appearance,
                        &format!("Assign to {brain}"),
                        ButtonVariant::Secondary,
                        assign.clone(),
                        Some(BrainDetailAction::AssignPending(note.id.clone())),
                    ))
                    .with_child(render_button(
                        appearance,
                        "Discard",
                        ButtonVariant::Secondary,
                        discard.clone(),
                        Some(BrainDetailAction::DiscardPending(note.id.clone())),
                    ))
                    .finish(),
            );
            if let Some(consent) = self.render_shared_consent(
                &SharedWrite::AssignPending(note.id.clone()),
                appearance,
                app,
            ) {
                note_column.add_child(consent);
            }
            column.add_child(
                Container::new(note_column.finish())
                    .with_vertical_padding(6.)
                    .with_border(Border::bottom(1.).with_border_fill(appearance.theme().outline()))
                    .finish(),
            );
        }
        column.finish()
    }
}

impl Entity for BrainDetailView {
    type Event = BrainDetailEvent;
}

impl TypedActionView for BrainDetailView {
    type Action = BrainDetailAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainDetailAction::Back => ctx.emit(BrainDetailEvent::Back),
            BrainDetailAction::Rename => {
                if let Some(brain) = self.brain.clone() {
                    ctx.emit(BrainDetailEvent::Rename(brain));
                }
            }
            BrainDetailAction::Merge => {
                if let Some(brain) = self.brain.clone() {
                    ctx.emit(BrainDetailEvent::Merge(brain));
                }
            }
            BrainDetailAction::RequestDelete => self.confirm_brain_delete = true,
            BrainDetailAction::CancelDelete => self.confirm_brain_delete = false,
            BrainDetailAction::ConfirmDelete { force } => {
                self.confirm_brain_delete = false;
                if let Some(brain) = self.brain.clone() {
                    let force = *force;
                    self.update_brains(ctx, move |model, ctx| {
                        model.remove_brain(brain, force, ctx)
                    });
                }
            }
            BrainDetailAction::Retry => self.reload(ctx),
            BrainDetailAction::LoadMore => self.load_notes(self.notes.len(), ctx),
            BrainDetailAction::OpenNote(id) => self.open_note(id.clone(), ctx),
            BrainDetailAction::CloseNote => self.close_note(),
            BrainDetailAction::StartEdit => self.start_edit(ctx),
            BrainDetailAction::CancelEdit
            | BrainDetailAction::CancelMove
            | BrainDetailAction::CancelForget => {
                self.shared_write = None;
                self.panel_mode = PanelMode::View;
            }
            BrainDetailAction::SaveEdit => self.save_edit(ctx),
            BrainDetailAction::SetEditKind(kind) => self.edit_kind = kind.clone(),
            BrainDetailAction::ToggleEditPin => self.edit_pinned = !self.edit_pinned,
            BrainDetailAction::StartMove => self.start_move(ctx),
            BrainDetailAction::MoveTo(brain) => {
                self.request_write(SharedWrite::MoveNote(brain.clone()), ctx)
            }
            BrainDetailAction::RequestForget => self.panel_mode = PanelMode::ConfirmForget,
            BrainDetailAction::ConfirmForget => self.forget_note(ctx),
            BrainDetailAction::AddRule => self.request_write(SharedWrite::AddRule, ctx),
            BrainDetailAction::RemoveRule(id) => self.remove_rule(id.clone(), ctx),
            BrainDetailAction::AssignPending(id) => {
                self.request_write(SharedWrite::AssignPending(id.clone()), ctx)
            }
            BrainDetailAction::ConfirmSharedWrite => {
                if let Some(write) = self.shared_write.take() {
                    self.run_write(write, ctx);
                }
            }
            BrainDetailAction::CancelSharedWrite => self.shared_write = None,
            BrainDetailAction::DiscardPending(id) => {
                let id = id.clone();
                self.update_brains(ctx, move |model, ctx| model.discard_pending(id, ctx));
            }
        }
        ctx.notify();
    }
}

impl View for BrainDetailView {
    fn ui_name() -> &'static str {
        "BrainDetailView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let Some(brain) = &self.brain else {
            return Flex::column().finish();
        };
        let body = match self.tab {
            DetailTab::Notes => self.render_notes(appearance, app),
            DetailTab::Rules => self.render_rules(appearance, app),
            DetailTab::Pending => self.render_pending(brain, appearance, app),
        };
        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(12.)
            .with_child(self.render_header(brain, appearance, app))
            .with_child(
                Flex::row()
                    .with_child(ChildView::new(&self.tabs).finish())
                    .finish(),
            )
            .with_child(body)
            .finish()
    }
}

#[cfg(test)]
#[path = "brain_detail_view_tests.rs"]
mod tests;
