use std::path::PathBuf;

use settings::{Setting as _, ToggleableSetting as _};
use warp_core::ui::theme::color::internal_colors;
use warp_editor::editor::NavigationKey;
use warp_errors::report_if_error;
use warpui::elements::{
    Border, ChildView, ClippedScrollStateHandle, ClippedScrollable, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, Element, Fill, Flex, MouseStateHandle, ParentElement, Radius,
    ScrollbarWidth, Text, Wrap,
};
use warpui::keymap::ContextPredicate;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::UiComponent;
use warpui::ui_components::switch::SwitchStateHandle;
use warpui::{
    Action, AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use super::{AgentWorkspacePageEvent, PageDescriptionWidget};
use crate::agent_workspace;
use crate::agent_workspace::rules::sync::{
    display_path, preview_managed_block, rules_source_changed_on_disk, save_rules_source,
};
use crate::agent_workspace::rules::targets::{render_agent_for, rules_target_label};
use crate::agent_workspace::rules::{RulesSync, RulesSyncEvent, RulesSyncStatus, TargetOutcome};
use crate::agent_workspace::settings::{AgentWorkspaceSettings, RulesTarget};
use crate::appearance::Appearance;
use crate::editor::{
    EditorOptions, EditorView, EnterAction, EnterSettings, Event as EditorEvent,
    PropagateAndNoOpNavigationKeys, TextOptions,
};
use crate::settings_view::settings_page::{
    CONTENT_FONT_SIZE, LocalOnlyIconState, MatchData, PageTitle, PageType, SettingsPageMeta,
    SettingsPageViewHandle, SettingsWidget, render_body_item,
};
use crate::settings_view::{SettingsAction, SettingsSection, ToggleSettingActionPair, ToggleState};
use crate::view_components::ToastFlavor;

/// Context flag present while automatic rules and subagents sync is on.
pub const AUTO_SYNC_CONTEXT_FLAG: &str = "AgentWorkspace_AutoSync";
/// Context flag present while rules are also written to the global CLI files.
pub const RULES_INCLUDE_GLOBAL_CONTEXT_FLAG: &str = "AgentWorkspace_RulesIncludeGlobal";

const RULES_EDITOR_HEIGHT: f32 = 520.;
const RULES_PREVIEW_HEIGHT: f32 = 320.;

#[derive(Clone, Debug, PartialEq)]
pub enum RulesPageAction {
    EditSource,
    SaveSource,
    RevertSource,
    SetPreviewTarget(RulesTarget),
    SyncNow,
    ToggleAutoSync,
    ToggleIncludeGlobal,
    ToggleTarget(RulesTarget),
}

pub struct RulesPageView {
    page: PageType<Self>,
    editor: ViewHandle<EditorView>,
    saved_text: Option<String>,
    confirm_overwrite: bool,
    preview_target: RulesTarget,
}

pub(super) fn is_dirty(current: &str, saved: Option<&str>) -> bool {
    current != saved.unwrap_or_default()
}

pub(super) fn preview_text(source: &str, target: RulesTarget, max_parallel: u32) -> String {
    match preview_managed_block(source, render_agent_for(target), max_parallel) {
        Ok(block) => block,
        Err(err) => format!("This text can't be written: {err}"),
    }
}

impl RulesPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        if ctx.has_singleton_model::<RulesSync>() {
            let rules = RulesSync::handle(ctx);
            rules.update(ctx, |rules, ctx| rules.start(ctx));
            ctx.subscribe_to_model(&rules, |me, _, event, ctx| {
                if *event == RulesSyncEvent::Synced && !me.dirty(ctx) {
                    me.load_source(ctx);
                }
                ctx.notify()
            });
        }
        let font_family = Appearance::as_ref(ctx).monospace_font_family();
        let editor = ctx.add_typed_action_view(|ctx| {
            let mut editor = EditorView::new(
                EditorOptions {
                    text: TextOptions {
                        font_family_override: Some(font_family),
                        ..Default::default()
                    },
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
            );
            editor.set_placeholder_text("# Rules", ctx);
            editor
        });
        ctx.subscribe_to_view(&editor, |_, editor, event, ctx| match event {
            EditorEvent::Edited(_) => ctx.notify(),
            EditorEvent::Navigate(NavigationKey::Up) => {
                editor.update(ctx, |editor, ctx| editor.move_up(ctx));
            }
            EditorEvent::Navigate(NavigationKey::Down) => {
                editor.update(ctx, |editor, ctx| editor.move_down(ctx));
            }
            _ => {}
        });
        if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            ctx.subscribe_to_model(&AgentWorkspaceSettings::handle(ctx), |_, _, _, ctx| {
                ctx.notify()
            });
        }

        let mut widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![
            Box::new(PageDescriptionWidget::new(
                "agent workspace rules RULES.md CLAUDE.md AGENTS.md GEMINI.md sync",
                "One RULES.md rendered into every agent CLI's user-level rules file. Blocks \
                 between `::: agent claude codex` and `:::` reach only the listed agents.",
            )),
            Box::new(RulesSourceWidget::default()),
            Box::new(RulesEditorWidget::default()),
            Box::new(RulesPreviewWidget::default()),
            Box::new(RulesSyncWidget::default()),
            Box::new(AutoSyncWidget::default()),
            Box::new(IncludeGlobalWidget::default()),
        ];
        widgets.extend(
            enum_iterator::all::<RulesTarget>()
                .map(|target| Box::new(RulesTargetWidget::new(target)) as Box<_>),
        );
        widgets.push(Box::new(RulesDestinationsWidget));
        let mut view = Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Rules"))),
            editor,
            saved_text: None,
            confirm_overwrite: false,
            preview_target: RulesTarget::Claude,
        };
        view.load_source(ctx);
        view
    }

    fn editor_text(&self, app: &AppContext) -> String {
        self.editor.as_ref(app).buffer_text(app)
    }

    fn dirty(&self, app: &AppContext) -> bool {
        is_dirty(&self.editor_text(app), self.saved_text.as_deref())
    }

    fn load_source(&mut self, ctx: &mut ViewContext<Self>) {
        let text = RulesSync::source_path().and_then(|path| std::fs::read_to_string(path).ok());
        let buffer = text.clone().unwrap_or_default();
        self.saved_text = text;
        self.confirm_overwrite = false;
        if self.editor_text(ctx) != buffer {
            self.editor
                .update(ctx, |editor, ctx| editor.set_buffer_text(&buffer, ctx));
        }
        ctx.notify();
    }

    fn save_source(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(path) = RulesSync::source_path() else {
            return;
        };
        let text = self.editor_text(ctx);
        if !self.confirm_overwrite
            && rules_source_changed_on_disk(&path, self.saved_text.as_deref())
        {
            self.confirm_overwrite = true;
            ctx.emit(AgentWorkspacePageEvent::ShowToast {
                message:
                    "RULES.md changed on disk since it was loaded. Save again to overwrite it."
                        .to_owned(),
                flavor: ToastFlavor::Error,
            });
            ctx.notify();
            return;
        }
        self.confirm_overwrite = false;
        match save_rules_source(&path, &text) {
            Ok(()) => {
                self.saved_text = Some(text);
                if ctx.has_singleton_model::<RulesSync>() {
                    RulesSync::handle(ctx).update(ctx, |rules, ctx| {
                        rules.refresh_source_exists(ctx);
                        rules.sync_now(ctx);
                    });
                }
                ctx.emit(AgentWorkspacePageEvent::ShowToast {
                    message: format!("Saved {}", display_path(&path)),
                    flavor: ToastFlavor::Success,
                });
            }
            Err(err) => ctx.emit(AgentWorkspacePageEvent::ShowToast {
                message: format!("Could not save RULES.md: {err}"),
                flavor: ToastFlavor::Error,
            }),
        }
    }

    fn edit_source(&mut self, ctx: &mut ViewContext<Self>) {
        let result = RulesSync::ensure_source();
        if ctx.has_singleton_model::<RulesSync>() {
            RulesSync::handle(ctx).update(ctx, |rules, ctx| rules.refresh_source_exists(ctx));
        }
        match result {
            Ok(path) => ctx.emit(AgentWorkspacePageEvent::OpenFile(path)),
            Err(err) => ctx.emit(AgentWorkspacePageEvent::ShowToast {
                message: format!("Could not create RULES.md: {err}"),
                flavor: ToastFlavor::Error,
            }),
        }
    }
}

pub fn init_actions_from_parent_view<T: Action + Clone>(
    app: &mut AppContext,
    context: &ContextPredicate,
    builder: fn(SettingsAction) -> T,
) {
    ToggleSettingActionPair::add_toggle_setting_action_pairs_as_bindings(
        vec![
            ToggleSettingActionPair::new(
                "agent workspace auto sync of rules and subagents",
                builder(SettingsAction::WorkspaceRules(
                    RulesPageAction::ToggleAutoSync,
                )),
                context,
                AUTO_SYNC_CONTEXT_FLAG,
            ),
            ToggleSettingActionPair::new(
                "agent workspace global rules files",
                builder(SettingsAction::WorkspaceRules(
                    RulesPageAction::ToggleIncludeGlobal,
                )),
                context,
                RULES_INCLUDE_GLOBAL_CONTEXT_FLAG,
            ),
        ],
        app,
    );
}

impl Entity for RulesPageView {
    type Event = AgentWorkspacePageEvent;
}

impl TypedActionView for RulesPageView {
    type Action = RulesPageAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            RulesPageAction::EditSource => self.edit_source(ctx),
            RulesPageAction::SaveSource => self.save_source(ctx),
            RulesPageAction::RevertSource => self.load_source(ctx),
            RulesPageAction::SetPreviewTarget(target) => self.preview_target = *target,
            RulesPageAction::SyncNow => {
                RulesSync::handle(ctx).update(ctx, |rules, ctx| rules.sync_now(ctx));
            }
            RulesPageAction::ToggleAutoSync => {
                AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.auto_sync.toggle_and_save_value(ctx));
                });
            }
            RulesPageAction::ToggleIncludeGlobal => {
                AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                    report_if_error!(settings.rules_include_global.toggle_and_save_value(ctx));
                });
                sync_rules_if_automatic(ctx);
            }
            RulesPageAction::ToggleTarget(target) => {
                AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                    let targets = toggled(settings.rules_targets.value(), *target);
                    report_if_error!(settings.rules_targets.set_value(targets, ctx));
                });
                sync_rules_if_automatic(ctx);
            }
        }
        ctx.notify();
    }
}

fn sync_rules_if_automatic(ctx: &mut ViewContext<RulesPageView>) {
    if *AgentWorkspaceSettings::as_ref(ctx).auto_sync.value() {
        RulesSync::handle(ctx).update(ctx, |rules, ctx| rules.sync_now(ctx));
    }
}

/// `targets` with `target` added or removed, in declaration order.
pub(super) fn toggled<T: PartialEq + Copy + enum_iterator::Sequence>(
    targets: &[T],
    target: T,
) -> Vec<T> {
    let enable = !targets.contains(&target);
    enum_iterator::all::<T>()
        .filter(|candidate| {
            if *candidate == target {
                enable
            } else {
                targets.contains(candidate)
            }
        })
        .collect()
}

impl View for RulesPageView {
    fn ui_name() -> &'static str {
        "RulesPageView"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        self.page.render(self, app)
    }
}

impl SettingsPageMeta for RulesPageView {
    fn section() -> SettingsSection {
        SettingsSection::WorkspaceRules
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

impl From<ViewHandle<RulesPageView>> for SettingsPageViewHandle {
    fn from(view_handle: ViewHandle<RulesPageView>) -> Self {
        SettingsPageViewHandle::WorkspaceRules(view_handle)
    }
}

/// A secondary button that dispatches `action`.
pub(super) fn action_button<A: Action + Clone>(
    label: &str,
    mouse_state: MouseStateHandle,
    disabled: bool,
    appearance: &Appearance,
    action: A,
) -> Box<dyn Element> {
    let mut button = appearance
        .ui_builder()
        .button(ButtonVariant::Secondary, mouse_state)
        .with_text_label(label.to_owned());
    if disabled {
        button = button.disabled();
        return button.build().finish();
    }
    button
        .build()
        .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
        .finish()
}

pub(super) fn switch<A: Action + Clone>(
    state: SwitchStateHandle,
    checked: bool,
    appearance: &Appearance,
    action: A,
) -> Box<dyn Element> {
    appearance
        .ui_builder()
        .switch(state)
        .check(checked)
        .build()
        .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
        .finish()
}

pub(super) fn secondary_text(text: String, appearance: &Appearance) -> Box<dyn Element> {
    Text::new(text, appearance.ui_font_family(), CONTENT_FONT_SIZE)
        .with_color(appearance.theme().nonactive_ui_text_color().into())
        .finish()
}

pub(super) fn sync_status_label(
    syncing: bool,
    synced_at: Option<String>,
    failure: Option<&str>,
) -> String {
    if syncing {
        return "Syncing…".to_owned();
    }
    if let Some(failure) = failure {
        return format!("Last sync failed: {failure}");
    }
    match synced_at {
        Some(at) => format!("Last synced at {at}"),
        None => "Not synced yet".to_owned(),
    }
}

pub(super) fn source_button_label(exists: bool) -> &'static str {
    if exists {
        "Open in editor"
    } else {
        "Create RULES.md"
    }
}

fn source_path_label() -> String {
    RulesSync::source_path()
        .map(|path| display_path(&path))
        .unwrap_or_else(|| "RULES.md".to_owned())
}

#[derive(Default)]
struct RulesSourceWidget {
    edit_button: MouseStateHandle,
}

impl SettingsWidget for RulesSourceWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace rules source RULES.md edit open editor"
    }

    fn render(
        &self,
        _view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let exists =
            app.has_singleton_model::<RulesSync>() && RulesSync::as_ref(app).source_exists();
        render_body_item::<RulesPageAction>(
            "Rules source".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            action_button(
                source_button_label(exists),
                self.edit_button.clone(),
                false,
                appearance,
                RulesPageAction::EditSource,
            ),
            Some(source_path_label()),
        )
    }
}

#[derive(Default)]
struct RulesEditorWidget {
    scroll: ClippedScrollStateHandle,
    save_button: MouseStateHandle,
    revert_button: MouseStateHandle,
}

impl SettingsWidget for RulesEditorWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace rules editor RULES.md edit save revert"
    }

    fn widget_id(&self) -> &'static str {
        "agent_workspace_rules_editor"
    }

    fn render(
        &self,
        view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let dirty = view.dirty(app);
        let editor = ConstrainedBox::new(
            Container::new(
                ClippedScrollable::vertical(
                    self.scroll.clone(),
                    ConstrainedBox::new(ChildView::new(&view.editor).finish())
                        .with_min_height(RULES_EDITOR_HEIGHT - 16.)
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
            .with_vertical_padding(8.)
            .finish(),
        )
        .with_height(RULES_EDITOR_HEIGHT)
        .finish();
        let status = if dirty {
            "Unsaved changes"
        } else if view.saved_text.is_none() {
            "RULES.md does not exist yet; saving creates it."
        } else {
            "Saved"
        };
        let buttons = Flex::row()
            .with_cross_axis_alignment(CrossAxisAlignment::Center)
            .with_spacing(8.)
            .with_child(action_button(
                "Save",
                self.save_button.clone(),
                !dirty,
                appearance,
                RulesPageAction::SaveSource,
            ))
            .with_child(action_button(
                "Revert",
                self.revert_button.clone(),
                !dirty,
                appearance,
                RulesPageAction::RevertSource,
            ))
            .with_child(secondary_text(status.to_owned(), appearance))
            .finish();
        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(editor)
            .with_child(Container::new(buttons).with_vertical_margin(8.).finish())
            .finish()
    }
}

struct RulesPreviewWidget {
    scroll: ClippedScrollStateHandle,
    target_buttons: Vec<(RulesTarget, MouseStateHandle)>,
}

impl Default for RulesPreviewWidget {
    fn default() -> Self {
        Self {
            scroll: Default::default(),
            target_buttons: enum_iterator::all::<RulesTarget>()
                .map(|target| (target, MouseStateHandle::default()))
                .collect(),
        }
    }
}

impl SettingsWidget for RulesPreviewWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace rules preview render claude codex opencode gemini antigravity block"
    }

    fn render(
        &self,
        view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let theme = appearance.theme();
        let mut targets = Wrap::row().with_spacing(6.).with_run_spacing(6.);
        for (target, mouse_state) in &self.target_buttons {
            let variant = if *target == view.preview_target {
                ButtonVariant::Accent
            } else {
                ButtonVariant::Secondary
            };
            let action = RulesPageAction::SetPreviewTarget(*target);
            targets.add_child(
                appearance
                    .ui_builder()
                    .button(variant, mouse_state.clone())
                    .with_centered_text_label(rules_target_label(*target).to_owned())
                    .build()
                    .on_click(move |ctx, _, _| ctx.dispatch_typed_action(action.clone()))
                    .finish(),
            );
        }
        let preview = preview_text(
            &view.editor_text(app),
            view.preview_target,
            RulesSync::max_parallel_subagents(app),
        );
        let block = ConstrainedBox::new(
            Container::new(
                ClippedScrollable::vertical(
                    self.scroll.clone(),
                    Text::new(
                        preview,
                        appearance.monospace_font_family(),
                        CONTENT_FONT_SIZE,
                    )
                    .with_color(theme.active_ui_text_color().into())
                    .finish(),
                    ScrollbarWidth::Auto,
                    theme.nonactive_ui_detail().into(),
                    theme.active_ui_detail().into(),
                    Fill::None,
                )
                .finish(),
            )
            .with_background(theme.surface_1())
            .with_border(Border::all(1.).with_border_color(internal_colors::neutral_4(theme)))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
            .with_uniform_padding(8.)
            .finish(),
        )
        .with_max_height(RULES_PREVIEW_HEIGHT)
        .finish();
        Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_child(secondary_text(
                "Preview of the managed block each agent receives, from the text above (unsaved \
                 changes included)."
                    .to_owned(),
                appearance,
            ))
            .with_child(
                Container::new(targets.finish())
                    .with_vertical_margin(8.)
                    .finish(),
            )
            .with_child(block)
            .finish()
    }
}

#[derive(Default)]
struct RulesSyncWidget {
    sync_button: MouseStateHandle,
}

impl SettingsWidget for RulesSyncWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace rules sync now status"
    }

    fn render(
        &self,
        _view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let (syncing, description) = if app.has_singleton_model::<RulesSync>() {
            let rules = RulesSync::as_ref(app);
            let description = match rules.status() {
                RulesSyncStatus::SourceMissing => {
                    format!(
                        "{} does not exist; nothing was written. Use \"Create RULES.md\" to \
                         start one.",
                        source_path_label()
                    )
                }
                RulesSyncStatus::Synced { at } => {
                    sync_status_label(false, Some(at.format("%H:%M:%S").to_string()), None)
                }
                RulesSyncStatus::Failed(message) => sync_status_label(false, None, Some(message)),
                RulesSyncStatus::Syncing => sync_status_label(true, None, None),
                RulesSyncStatus::NeverSynced => sync_status_label(false, None, None),
            };
            (rules.is_syncing(), description)
        } else {
            (false, sync_status_label(false, None, None))
        };
        render_body_item::<RulesPageAction>(
            "Sync rules".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            action_button(
                "Sync now",
                self.sync_button.clone(),
                syncing,
                appearance,
                RulesPageAction::SyncNow,
            ),
            Some(description),
        )
    }
}

#[derive(Default)]
struct AutoSyncWidget {
    switch_state: SwitchStateHandle,
}

impl SettingsWidget for AutoSyncWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace sync automatically auto rules subagents startup"
    }

    fn render(
        &self,
        _view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        render_body_item::<RulesPageAction>(
            "Sync automatically".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            switch(
                self.switch_state.clone(),
                *AgentWorkspaceSettings::as_ref(app).auto_sync.value(),
                appearance,
                RulesPageAction::ToggleAutoSync,
            ),
            Some(
                "Re-sync rules and subagents when their sources change, when an account is added \
                 and at startup."
                    .to_owned(),
            ),
        )
    }
}

#[derive(Default)]
struct IncludeGlobalWidget {
    switch_state: SwitchStateHandle,
}

impl SettingsWidget for IncludeGlobalWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace rules global files ~/.claude ~/.codex opencode gemini"
    }

    fn render(
        &self,
        _view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        render_body_item::<RulesPageAction>(
            "Also write global files".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            switch(
                self.switch_state.clone(),
                *AgentWorkspaceSettings::as_ref(app)
                    .rules_include_global
                    .value(),
                appearance,
                RulesPageAction::ToggleIncludeGlobal,
            ),
            Some(
                "Write ~/.claude/CLAUDE.md, ~/.codex/AGENTS.md, ~/.config/opencode/AGENTS.md and \
                 ~/.gemini/GEMINI.md besides each account's files."
                    .to_owned(),
            ),
        )
    }
}

struct RulesTargetWidget {
    target: RulesTarget,
    switch_state: SwitchStateHandle,
}

impl RulesTargetWidget {
    fn new(target: RulesTarget) -> Self {
        Self {
            target,
            switch_state: SwitchStateHandle::default(),
        }
    }
}

impl SettingsWidget for RulesTargetWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        match self.target {
            RulesTarget::Claude => "agent workspace rules destination claude code CLAUDE.md",
            RulesTarget::Codex => "agent workspace rules destination codex AGENTS.md",
            RulesTarget::OpenCode => "agent workspace rules destination opencode AGENTS.md",
            RulesTarget::Gemini => "agent workspace rules destination gemini antigravity GEMINI.md",
        }
    }

    fn widget_id(&self) -> &'static str {
        match self.target {
            RulesTarget::Claude => "agent_workspace_rules_target_claude",
            RulesTarget::Codex => "agent_workspace_rules_target_codex",
            RulesTarget::OpenCode => "agent_workspace_rules_target_opencode",
            RulesTarget::Gemini => "agent_workspace_rules_target_gemini",
        }
    }

    fn render(
        &self,
        _view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let enabled = AgentWorkspaceSettings::as_ref(app)
            .rules_targets
            .value()
            .contains(&self.target);
        render_body_item::<RulesPageAction>(
            format!("Write rules for {}", rules_target_label(self.target)),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            switch(
                self.switch_state.clone(),
                enabled,
                appearance,
                RulesPageAction::ToggleTarget(self.target),
            ),
            None,
        )
    }
}

struct RulesDestinationsWidget;

impl SettingsWidget for RulesDestinationsWidget {
    type View = RulesPageView;

    fn search_terms(&self) -> &str {
        "agent workspace rules destinations status last result backup"
    }

    fn render(
        &self,
        _view: &RulesPageView,
        appearance: &Appearance,
        app: &AppContext,
    ) -> Box<dyn Element> {
        let mut column = Flex::column();
        let rows: Vec<(String, PathBuf, String)> = if app.has_singleton_model::<RulesSync>()
            && !RulesSync::as_ref(app).results().is_empty()
        {
            RulesSync::as_ref(app)
                .results()
                .iter()
                .map(|result| {
                    let mut status = result.outcome.summary();
                    for warning in &result.warnings {
                        status.push_str(&format!(" ({warning})"));
                    }
                    (
                        format!("{} · {}", result.agent.display_name(), result.scope),
                        result.path.clone(),
                        status,
                    )
                })
                .collect()
        } else {
            RulesSync::destinations(app)
                .into_iter()
                .map(|destination| {
                    (
                        format!(
                            "{} · {}",
                            destination.agent.display_name(),
                            destination.scope.label()
                        ),
                        destination.path,
                        TargetOutcome::Skipped("not synced yet".to_owned()).summary(),
                    )
                })
                .collect()
        };
        if rows.is_empty() {
            column.add_child(secondary_text(
                "No destinations: add an account or turn on global files.".to_owned(),
                appearance,
            ));
        }
        for (label, path, status) in rows {
            column.add_child(render_body_item::<RulesPageAction>(
                label,
                None,
                LocalOnlyIconState::Hidden,
                ToggleState::Enabled,
                appearance,
                secondary_text(status, appearance),
                Some(display_path(&path)),
            ));
        }
        column.finish()
    }
}

#[cfg(test)]
#[path = "rules_page_tests.rs"]
mod tests;
