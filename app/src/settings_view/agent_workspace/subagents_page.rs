use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use chrono::Local;
use settings::Setting as _;
use warp_core::ui::theme::color::internal_colors;
use warp_errors::report_if_error;
use warpui::elements::{
    Border, ChildView, Clipped, ConstrainedBox, Container, CornerRadius, CrossAxisAlignment,
    Element, Expanded, Flex, MouseStateHandle, ParentElement, Radius, Text,
};
use warpui::fonts::Weight;
use warpui::keymap::ContextPredicate;
use warpui::ui_components::components::{Coords, UiComponentStyles};
use warpui::ui_components::switch::SwitchStateHandle;
use warpui::{
    Action, AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use super::rules_page::{action_button, secondary_text, switch, sync_status_label, toggled};
use super::subagent_form_modal::{SubagentFormEvent, SubagentFormModal, title};
use super::{AgentWorkspacePageEvent, PageDescriptionWidget};
use crate::agent_workspace;
use crate::agent_workspace::rules::RulesSync;
use crate::agent_workspace::rules::render::parse_frontmatter;
use crate::agent_workspace::rules::sync::display_path;
use crate::agent_workspace::settings::{
    AgentWorkspaceSettings, MAX_PARALLEL_SUBAGENTS_RANGE, SubagentTarget,
    clamp_max_parallel_subagents,
};
use crate::agent_workspace::subagents::source::{
    SubagentForm, duplicate_subagent, save_subagent_form, trash_subagent,
};
use crate::agent_workspace::subagents::sync::{PLUGIN_INSTALL_SCOPE, SubagentResult};
use crate::agent_workspace::subagents::{SubagentSource, SubagentSync, SubagentSyncStatus};
use crate::appearance::Appearance;
use crate::editor::{
    EditorView, Event as EditorEvent, PropagateAndNoOpNavigationKeys, SingleLineEditorOptions,
    TextOptions,
};
use crate::modal::{Modal, ModalEvent, ModalViewState};
use crate::settings_view::settings_page::{
    CONTENT_FONT_SIZE, LocalOnlyIconState, MatchData, PageTitle, PageType, SettingsPageMeta,
    SettingsPageViewHandle, SettingsWidget, render_body_item,
};
use crate::settings_view::{SettingsAction, SettingsSection, ToggleState};
use crate::view_components::ToastFlavor;

#[derive(Clone, Debug, PartialEq)]
pub enum SubagentsPageAction {
    NewSubagent,
    EditSubagent(PathBuf),
    OpenSubagent(PathBuf),
    DuplicateSubagent(PathBuf),
    RequestDelete(PathBuf),
    ConfirmDelete(PathBuf),
    CancelDelete,
    SyncNow,
    ToggleTarget(SubagentTarget),
    SetMaxParallel(u32),
}

#[derive(Default)]
struct RowMouseStates {
    edit: MouseStateHandle,
    duplicate: MouseStateHandle,
    open: MouseStateHandle,
    delete: MouseStateHandle,
    cancel_delete: MouseStateHandle,
}

pub struct SubagentsPageView {
    page: PageType<Self>,
    modal: ModalViewState<Modal<SubagentFormModal>>,
    search_editor: ViewHandle<EditorView>,
    query: String,
    row_mouse_states: RefCell<HashMap<PathBuf, RowMouseStates>>,
    pending_delete: Option<PathBuf>,
}

impl SubagentsPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        if ctx.has_singleton_model::<SubagentSync>() {
            let subagents = SubagentSync::handle(ctx);
            subagents.update(ctx, |subagents, ctx| subagents.start(ctx));
            ctx.subscribe_to_model(&subagents, |_, _, _, ctx| ctx.notify());
        }
        if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            ctx.subscribe_to_model(&AgentWorkspaceSettings::handle(ctx), |_, _, _, ctx| {
                ctx.notify()
            });
        }

        let body = ctx.add_typed_action_view(SubagentFormModal::new);
        ctx.subscribe_to_view(&body, |me, _, event, ctx| me.handle_form_event(event, ctx));
        let modal = ctx.add_typed_action_view(|ctx| {
            Modal::new(Some("New subagent".to_owned()), body, ctx)
                .with_modal_style(UiComponentStyles {
                    width: Some(640.),
                    height: Some(720.),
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
                    height: Some(660.),
                    ..Default::default()
                })
                .with_background_opacity(100)
                .with_dismiss_on_click()
        });
        ctx.subscribe_to_view(&modal, |me, _, event, ctx| match event {
            ModalEvent::Close => me.close_modal(ctx),
        });

        let font_family = Appearance::as_ref(ctx).ui_font_family();
        let search_editor = ctx.add_typed_action_view(|ctx| {
            let mut editor = EditorView::single_line(
                SingleLineEditorOptions {
                    text: TextOptions {
                        font_family_override: Some(font_family),
                        ..Default::default()
                    },
                    propagate_and_no_op_vertical_navigation_keys:
                        PropagateAndNoOpNavigationKeys::Always,
                    ..Default::default()
                },
                ctx,
            );
            editor.set_placeholder_text("Search subagents", ctx);
            editor
        });
        ctx.subscribe_to_view(&search_editor, |me, editor, event, ctx| {
            if let EditorEvent::Edited(_) = event {
                me.query = editor.as_ref(ctx).buffer_text(ctx);
                ctx.notify();
            }
        });

        let mut widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![
            Box::new(PageDescriptionWidget::new(
                "agent workspace subagents agents sync claude codex opencode antigravity",
                "Subagents from ~/.warp-oss/agents written in each agent CLI's format. Files \
                 Warp did not write are never touched.",
            )),
            Box::new(MaxParallelWidget::default()),
            Box::new(SubagentsSyncWidget::default()),
        ];
        widgets.extend(
            enum_iterator::all::<SubagentTarget>()
                .map(|target| Box::new(SubagentTargetWidget::new(target)) as Box<_>),
        );
        widgets.push(Box::new(SubagentToolbarWidget::default()));
        widgets.push(Box::new(SubagentListWidget));
        Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Subagents"))),
            modal: ModalViewState::new(modal),
            search_editor,
            query: String::new(),
            row_mouse_states: RefCell::new(HashMap::new()),
            pending_delete: None,
        }
    }

    pub fn get_modal_content(&self) -> Option<Box<dyn Element>> {
        self.modal.is_open().then(|| self.modal.render())
    }

    fn toast(&self, message: String, flavor: ToastFlavor, ctx: &mut ViewContext<Self>) {
        ctx.emit(AgentWorkspacePageEvent::ShowToast { message, flavor });
    }

    fn sync_subagents(ctx: &mut ViewContext<Self>) {
        if ctx.has_singleton_model::<SubagentSync>() {
            SubagentSync::handle(ctx).update(ctx, |subagents, ctx| subagents.sync_now(ctx));
        }
    }

    fn open_modal(
        &mut self,
        previous: Option<PathBuf>,
        form: SubagentForm,
        ctx: &mut ViewContext<Self>,
    ) {
        self.pending_delete = None;
        self.modal.open();
        let title = title(previous.as_ref()).to_owned();
        self.modal.view.update(ctx, |modal, ctx| {
            modal.set_title(Some(title));
            modal
                .body()
                .update(ctx, |body, ctx| body.on_open(previous, form, ctx));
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

    fn handle_form_event(&mut self, event: &SubagentFormEvent, ctx: &mut ViewContext<Self>) {
        let (previous, form) = match event {
            SubagentFormEvent::Close => return self.close_modal(ctx),
            SubagentFormEvent::Submit { previous, form } => (previous, form),
        };
        let Some(dir) = SubagentSync::source_dir() else {
            return;
        };
        match save_subagent_form(&dir, previous.as_deref(), form) {
            Ok(path) => {
                self.close_modal(ctx);
                Self::sync_subagents(ctx);
                self.toast(
                    format!("Saved {}", display_path(&path)),
                    ToastFlavor::Success,
                    ctx,
                );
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

    fn new_subagent(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(dir) = SubagentSync::source_dir() else {
            return;
        };
        self.open_modal(None, SubagentForm::template(&dir), ctx);
    }

    fn edit_subagent(&mut self, path: &Path, ctx: &mut ViewContext<Self>) {
        let fallback = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let form = std::fs::read_to_string(path)
            .map_err(|err| err.to_string())
            .and_then(|markdown| SubagentForm::from_markdown(&markdown, &fallback));
        match form {
            Ok(form) => self.open_modal(Some(path.to_path_buf()), form, ctx),
            Err(reason) => self.toast(
                format!("Can't edit {fallback} in the form: {reason}. Use \"Open .md\"."),
                ToastFlavor::Error,
                ctx,
            ),
        }
    }

    fn duplicate(&mut self, path: &Path, ctx: &mut ViewContext<Self>) {
        let Some(dir) = SubagentSync::source_dir() else {
            return;
        };
        match duplicate_subagent(&dir, path) {
            Ok(copy) => {
                Self::sync_subagents(ctx);
                self.toast(
                    format!("Created {}", display_path(&copy)),
                    ToastFlavor::Success,
                    ctx,
                );
            }
            Err(err) => self.toast(
                format!("Could not duplicate the subagent: {err}"),
                ToastFlavor::Error,
                ctx,
            ),
        }
    }

    fn delete(&mut self, path: &Path, ctx: &mut ViewContext<Self>) {
        self.pending_delete = None;
        let Some(dir) = SubagentSync::source_dir() else {
            return;
        };
        match trash_subagent(&dir, path, Local::now()) {
            Ok(trashed) => {
                Self::sync_subagents(ctx);
                self.toast(
                    format!("Moved to {}", display_path(&trashed)),
                    ToastFlavor::Success,
                    ctx,
                );
            }
            Err(err) => self.toast(
                format!("Could not delete the subagent: {err}"),
                ToastFlavor::Error,
                ctx,
            ),
        }
    }

    fn set_max_parallel(&mut self, value: u32, ctx: &mut ViewContext<Self>) {
        let value = clamp_max_parallel_subagents(value);
        AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
            report_if_error!(settings.max_parallel_subagents.set_value(value, ctx));
        });
        if *AgentWorkspaceSettings::as_ref(ctx).auto_sync.value()
            && ctx.has_singleton_model::<RulesSync>()
        {
            RulesSync::handle(ctx).update(ctx, |rules, ctx| rules.sync_now(ctx));
        }
    }
}

pub fn init_actions_from_parent_view<T: Action + Clone>(
    _app: &mut AppContext,
    _context: &ContextPredicate,
    _builder: fn(SettingsAction) -> T,
) {
}

impl Entity for SubagentsPageView {
    type Event = AgentWorkspacePageEvent;
}

impl TypedActionView for SubagentsPageView {
    type Action = SubagentsPageAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            SubagentsPageAction::NewSubagent => self.new_subagent(ctx),
            SubagentsPageAction::EditSubagent(path) => self.edit_subagent(path, ctx),
            SubagentsPageAction::OpenSubagent(path) => {
                ctx.emit(AgentWorkspacePageEvent::OpenFile(path.clone()))
            }
            SubagentsPageAction::DuplicateSubagent(path) => self.duplicate(path, ctx),
            SubagentsPageAction::RequestDelete(path) => self.pending_delete = Some(path.clone()),
            SubagentsPageAction::ConfirmDelete(path) => self.delete(path, ctx),
            SubagentsPageAction::CancelDelete => self.pending_delete = None,
            SubagentsPageAction::SyncNow => Self::sync_subagents(ctx),
            SubagentsPageAction::ToggleTarget(target) => {
                AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                    let targets = toggled(settings.subagent_targets.value(), *target);
                    report_if_error!(settings.subagent_targets.set_value(targets, ctx));
                });
                if *AgentWorkspaceSettings::as_ref(ctx).auto_sync.value() {
                    Self::sync_subagents(ctx);
                }
            }
            SubagentsPageAction::SetMaxParallel(value) => self.set_max_parallel(*value, ctx),
        }
        ctx.notify();
    }
}

impl View for SubagentsPageView {
    fn ui_name() -> &'static str {
        "SubagentsPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl SettingsPageMeta for SubagentsPageView {
    fn section() -> SettingsSection {
        SettingsSection::WorkspaceSubagents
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

impl From<ViewHandle<SubagentsPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<SubagentsPageView>) -> Self {
        SettingsPageViewHandle::WorkspaceSubagents(view_handle)
    }
}

pub(super) fn subagent_target_label(target: SubagentTarget) -> &'static str {
    match target {
        SubagentTarget::Claude => "Claude Code",
        SubagentTarget::Codex => "Codex",
        SubagentTarget::OpenCode => "OpenCode",
        SubagentTarget::Antigravity => "Antigravity",
    }
}

pub(super) fn result_summary<'a>(results: impl Iterator<Item = &'a SubagentResult>) -> String {
    let lines: Vec<String> = results
        .map(|result| {
            format!(
                "{} · {}: {}",
                subagent_target_label(result.target),
                result.scope,
                result.outcome.summary()
            )
        })
        .collect();
    if lines.is_empty() {
        "Not synced yet".to_owned()
    } else {
        lines.join("\n")
    }
}

pub(super) fn source_description(source: &SubagentSource) -> String {
    parse_frontmatter(&source.markdown)
        .attributes
        .get("description")
        .cloned()
        .unwrap_or_default()
}

pub(super) fn matches_query(source: &SubagentSource, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || source.name.to_lowercase().contains(&query)
        || source_description(source).to_lowercase().contains(&query)
}

pub(super) fn list_counter(shown: usize, total: usize) -> String {
    if shown == total {
        format!("{total} subagents")
    } else {
        format!("{shown} of {total} subagents")
    }
}

#[derive(Default)]
struct MaxParallelWidget {
    minus: MouseStateHandle,
    plus: MouseStateHandle,
}

impl SettingsWidget for MaxParallelWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace subagents max parallel limit concurrent at once"
    }

    fn widget_id(&self) -> &'static str {
        "agent_workspace_subagents_max_parallel"
    }

    fn render(
        &self,
        _view: &SubagentsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let value = clamp_max_parallel_subagents(
            *AgentWorkspaceSettings::as_ref(app)
                .max_parallel_subagents
                .value(),
        );
        let controls = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_child(action_button(
                "−",
                self.minus.clone(),
                value <= *MAX_PARALLEL_SUBAGENTS_RANGE.start(),
                appearance,
                SubagentsPageAction::SetMaxParallel(value.saturating_sub(1)),
            ))
            .with_child(
                Container::new(
                    Text::new(
                        value.to_string(),
                        appearance.ui_font_family(),
                        CONTENT_FONT_SIZE,
                    )
                    .with_color(appearance.theme().active_ui_text_color().into())
                    .finish(),
                )
                .with_horizontal_margin(12.)
                .finish(),
            )
            .with_child(action_button(
                "+",
                self.plus.clone(),
                value >= *MAX_PARALLEL_SUBAGENTS_RANGE.end(),
                appearance,
                SubagentsPageAction::SetMaxParallel(value + 1),
            ))
            .finish();
        render_body_item::<SubagentsPageAction>(
            "Parallel subagents".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            controls,
            Some(
                "How many subagents an agent may run at once (1-20). Written into the rules \
                 wherever RULES.md says {{max_parallel_subagents}}."
                    .to_owned(),
            ),
        )
    }
}

#[derive(Default)]
struct SubagentsSyncWidget {
    sync_button: MouseStateHandle,
}

impl SettingsWidget for SubagentsSyncWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace subagents sync now status agy plugin install"
    }

    fn render(
        &self,
        _view: &SubagentsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let (syncing, description) = if app.has_singleton_model::<SubagentSync>() {
            let subagents = SubagentSync::as_ref(app);
            let description = match subagents.status() {
                SubagentSyncStatus::Synced { at } => {
                    sync_status_label(false, Some(at.format("%H:%M:%S").to_string()), None)
                }
                SubagentSyncStatus::Failed(message) => {
                    sync_status_label(false, None, Some(message))
                }
                SubagentSyncStatus::Syncing => sync_status_label(true, None, None),
                SubagentSyncStatus::NeverSynced => sync_status_label(false, None, None),
            };
            (subagents.is_syncing(), description)
        } else {
            (false, sync_status_label(false, None, None))
        };
        render_body_item::<SubagentsPageAction>(
            "Sync subagents".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            action_button(
                "Sync now",
                self.sync_button.clone(),
                syncing,
                appearance,
                SubagentsPageAction::SyncNow,
            ),
            Some(description),
        )
    }
}

struct SubagentTargetWidget {
    target: SubagentTarget,
    switch_state: SwitchStateHandle,
}

impl SubagentTargetWidget {
    fn new(target: SubagentTarget) -> Self {
        Self {
            target,
            switch_state: SwitchStateHandle::default(),
        }
    }
}

impl SettingsWidget for SubagentTargetWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        match self.target {
            SubagentTarget::Claude => "agent workspace subagents destination claude code agents md",
            SubagentTarget::Codex => "agent workspace subagents destination codex toml",
            SubagentTarget::OpenCode => "agent workspace subagents destination opencode agents md",
            SubagentTarget::Antigravity => {
                "agent workspace subagents destination antigravity agy plugin"
            }
        }
    }

    fn widget_id(&self) -> &'static str {
        match self.target {
            SubagentTarget::Claude => "agent_workspace_subagents_target_claude",
            SubagentTarget::Codex => "agent_workspace_subagents_target_codex",
            SubagentTarget::OpenCode => "agent_workspace_subagents_target_opencode",
            SubagentTarget::Antigravity => "agent_workspace_subagents_target_antigravity",
        }
    }

    fn render(
        &self,
        _view: &SubagentsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let enabled = AgentWorkspaceSettings::as_ref(app)
            .subagent_targets
            .value()
            .contains(&self.target);
        render_body_item::<SubagentsPageAction>(
            format!("Write subagents for {}", subagent_target_label(self.target)),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            switch(
                self.switch_state.clone(),
                enabled,
                appearance,
                SubagentsPageAction::ToggleTarget(self.target),
            ),
            None,
        )
    }
}

#[derive(Default)]
struct SubagentToolbarWidget {
    new_button: MouseStateHandle,
}

impl SettingsWidget for SubagentToolbarWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace new subagent create add search filter agents folder"
    }

    fn render(
        &self,
        view: &SubagentsPageView,
        appearance: &Appearance,
        _app: &AppContext,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let search =
            Container::new(Clipped::new(ChildView::new(&view.search_editor).finish()).finish())
                .with_background(theme.surface_2())
                .with_border(Border::all(1.).with_border_color(internal_colors::neutral_4(theme)))
                .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
                .with_horizontal_padding(8.)
                .with_vertical_padding(6.)
                .finish();
        Container::new(
            Flex::row()
                .with_cross_axis_alignment(CrossAxisAlignment::Center)
                .with_child(Expanded::new(1., search).finish())
                .with_child(
                    Container::new(action_button(
                        "New subagent",
                        self.new_button.clone(),
                        SubagentSync::source_dir().is_none(),
                        appearance,
                        SubagentsPageAction::NewSubagent,
                    ))
                    .with_margin_left(12.)
                    .finish(),
                )
                .finish(),
        )
        .with_vertical_margin(8.)
        .finish()
    }
}

struct SubagentListWidget;

impl SubagentListWidget {
    fn row_buttons(
        view: &SubagentsPageView,
        source: &SubagentSource,
        appearance: &Appearance,
    ) -> Box<dyn Element> {
        let mut states = view.row_mouse_states.borrow_mut();
        let mouse = states.entry(source.path.clone()).or_default();
        let mut buttons = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(6.);
        if view.pending_delete.as_ref() == Some(&source.path) {
            buttons.add_child(action_button(
                "Cancel",
                mouse.cancel_delete.clone(),
                false,
                appearance,
                SubagentsPageAction::CancelDelete,
            ));
            buttons.add_child(action_button(
                "Move to trash",
                mouse.delete.clone(),
                false,
                appearance,
                SubagentsPageAction::ConfirmDelete(source.path.clone()),
            ));
            return buttons.finish();
        }
        buttons.add_child(action_button(
            "Edit",
            mouse.edit.clone(),
            false,
            appearance,
            SubagentsPageAction::EditSubagent(source.path.clone()),
        ));
        buttons.add_child(action_button(
            "Duplicate",
            mouse.duplicate.clone(),
            false,
            appearance,
            SubagentsPageAction::DuplicateSubagent(source.path.clone()),
        ));
        buttons.add_child(action_button(
            "Open .md",
            mouse.open.clone(),
            false,
            appearance,
            SubagentsPageAction::OpenSubagent(source.path.clone()),
        ));
        buttons.add_child(action_button(
            "Delete",
            mouse.delete.clone(),
            false,
            appearance,
            SubagentsPageAction::RequestDelete(source.path.clone()),
        ));
        buttons.finish()
    }
}

impl SettingsWidget for SubagentListWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace subagents list edit duplicate delete trash errors results"
    }

    fn render(
        &self,
        view: &SubagentsPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let mut column = Flex::column();
        if !app.has_singleton_model::<SubagentSync>() {
            return column.finish();
        }
        let subagents = SubagentSync::as_ref(app);
        let sources: Vec<&SubagentSource> = subagents
            .sources()
            .iter()
            .filter(|source| matches_query(source, &view.query))
            .collect();
        if subagents.sources().is_empty() {
            column.add_child(secondary_text(
                "No subagents yet. Use \"New subagent\" to create one.".to_owned(),
                appearance,
            ));
        } else {
            column.add_child(secondary_text(
                list_counter(sources.len(), subagents.sources().len()),
                appearance,
            ));
        }
        for source in sources {
            let mut description = source_description(source);
            let status = if view.pending_delete.as_ref() == Some(&source.path) {
                "Move this subagent to agents/.trash? Its synced copies are removed on the next \
                 sync."
                    .to_owned()
            } else if source.is_valid() {
                result_summary(subagents.results().iter().filter(|result| {
                    result.subagent == source.name && result.scope != PLUGIN_INSTALL_SCOPE
                }))
            } else {
                format!("Not synced: {}", source.errors.join("; "))
            };
            if !description.is_empty() {
                description.push('\n');
            }
            description.push_str(&status);
            column.add_child(render_body_item::<SubagentsPageAction>(
                source.name.clone(),
                None,
                LocalOnlyIconState::Hidden,
                ToggleState::Enabled,
                appearance,
                ConstrainedBox::new(Self::row_buttons(view, source, appearance))
                    .with_max_width(420.)
                    .finish(),
                Some(description),
            ));
        }
        let plugin_rows: Vec<&SubagentResult> = subagents
            .results()
            .iter()
            .filter(|result| {
                result.target == SubagentTarget::Antigravity && result.scope == PLUGIN_INSTALL_SCOPE
            })
            .collect();
        if !plugin_rows.is_empty() {
            column.add_child(render_body_item::<SubagentsPageAction>(
                "Antigravity plugin".into(),
                None,
                LocalOnlyIconState::Hidden,
                ToggleState::Enabled,
                appearance,
                secondary_text(result_summary(plugin_rows.into_iter()), appearance),
                agent_workspace::paths::WorkspacePaths::from_app()
                    .map(|paths| display_path(&paths.antigravity_plugin_dir())),
            ));
        }
        column.finish()
    }
}

#[cfg(test)]
#[path = "subagents_page_tests.rs"]
mod tests;
