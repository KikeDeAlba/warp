use std::path::PathBuf;

use settings::Setting as _;
use warp_errors::report_if_error;
use warpui::elements::{Element, Flex, MouseStateHandle, ParentElement};
use warpui::keymap::ContextPredicate;
use warpui::ui_components::switch::SwitchStateHandle;
use warpui::{
    Action, AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use super::rules_page::{action_button, secondary_text, switch, sync_status_label, toggled};
use super::{AgentWorkspacePageEvent, PageDescriptionWidget};
use crate::agent_workspace;
use crate::agent_workspace::rules::sync::display_path;
use crate::agent_workspace::settings::{AgentWorkspaceSettings, SubagentTarget};
use crate::agent_workspace::subagents::source::create_subagent_source;
use crate::agent_workspace::subagents::sync::{PLUGIN_INSTALL_SCOPE, SubagentResult};
use crate::agent_workspace::subagents::{SubagentSync, SubagentSyncStatus};
use crate::appearance::Appearance;
use crate::settings_view::settings_page::{
    LocalOnlyIconState, MatchData, PageTitle, PageType, SettingsPageMeta, SettingsPageViewHandle,
    SettingsWidget, render_body_item,
};
use crate::settings_view::{SettingsAction, SettingsSection, ToggleState};
use crate::view_components::ToastFlavor;

#[derive(Clone, Debug, PartialEq)]
pub enum SubagentsPageAction {
    NewSubagent,
    EditSubagent(PathBuf),
    SyncNow,
    ToggleTarget(SubagentTarget),
}

pub struct SubagentsPageView {
    page: PageType<Self>,
    edit_buttons: Vec<MouseStateHandle>,
}

impl SubagentsPageView {
    pub fn new(ctx: &mut ViewContext<Self>) -> Self {
        if ctx.has_singleton_model::<SubagentSync>() {
            let subagents = SubagentSync::handle(ctx);
            subagents.update(ctx, |subagents, ctx| subagents.start(ctx));
            ctx.subscribe_to_model(&subagents, |view, _, _, ctx| {
                view.refresh_row_states(ctx);
                ctx.notify();
            });
        }
        if ctx.has_singleton_model::<AgentWorkspaceSettings>() {
            ctx.subscribe_to_model(&AgentWorkspaceSettings::handle(ctx), |_, _, _, ctx| {
                ctx.notify()
            });
        }

        let mut widgets: Vec<Box<dyn SettingsWidget<View = Self>>> = vec![
            Box::new(PageDescriptionWidget::new(
                "agent workspace subagents agents sync claude codex opencode antigravity",
                "Subagents from ~/.warp-oss/agents written in each agent CLI's format. Files \
                 Warp did not write are never touched.",
            )),
            Box::new(NewSubagentWidget::default()),
            Box::new(SubagentsSyncWidget::default()),
        ];
        widgets.extend(
            enum_iterator::all::<SubagentTarget>()
                .map(|target| Box::new(SubagentTargetWidget::new(target)) as Box<_>),
        );
        widgets.push(Box::new(SubagentListWidget));
        let mut view = Self {
            page: PageType::new_uncategorized(widgets, Some(PageTitle::new("Subagents"))),
            edit_buttons: Vec::new(),
        };
        view.refresh_row_states(ctx);
        view
    }

    fn refresh_row_states(&mut self, ctx: &mut ViewContext<Self>) {
        let count = if ctx.has_singleton_model::<SubagentSync>() {
            SubagentSync::as_ref(ctx).sources().len()
        } else {
            0
        };
        self.edit_buttons
            .resize_with(count, MouseStateHandle::default);
    }

    fn new_subagent(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(dir) = SubagentSync::source_dir() else {
            return;
        };
        match create_subagent_source(&dir) {
            Ok(path) => ctx.emit(AgentWorkspacePageEvent::OpenFile(path)),
            Err(err) => ctx.emit(AgentWorkspacePageEvent::ShowToast {
                message: format!("Could not create the subagent: {err}"),
                flavor: ToastFlavor::Error,
            }),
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
            SubagentsPageAction::EditSubagent(path) => {
                ctx.emit(AgentWorkspacePageEvent::OpenFile(path.clone()))
            }
            SubagentsPageAction::SyncNow => {
                SubagentSync::handle(ctx).update(ctx, |subagents, ctx| subagents.sync_now(ctx));
            }
            SubagentsPageAction::ToggleTarget(target) => {
                AgentWorkspaceSettings::handle(ctx).update(ctx, |settings, ctx| {
                    let targets = toggled(settings.subagent_targets.value(), *target);
                    report_if_error!(settings.subagent_targets.set_value(targets, ctx));
                });
                if *AgentWorkspaceSettings::as_ref(ctx).auto_sync.value() {
                    SubagentSync::handle(ctx).update(ctx, |subagents, ctx| subagents.sync_now(ctx));
                }
            }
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

/// One line per destination of a subagent: `<CLI> · <scope>: <outcome>`.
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

#[derive(Default)]
struct NewSubagentWidget {
    button: MouseStateHandle,
}

impl SettingsWidget for NewSubagentWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace new subagent create add agents folder"
    }

    fn render(
        &self,
        _view: &SubagentsPageView,
        appearance: &Appearance,
        _app: &AppContext,
    ) -> Box<dyn Element> {
        let folder = SubagentSync::source_dir()
            .map(|dir| display_path(&dir))
            .unwrap_or_else(|| "agents".to_owned());
        render_body_item::<SubagentsPageAction>(
            "New subagent".into(),
            None,
            LocalOnlyIconState::Hidden,
            ToggleState::Enabled,
            appearance,
            action_button(
                "New subagent",
                self.button.clone(),
                SubagentSync::source_dir().is_none(),
                appearance,
                SubagentsPageAction::NewSubagent,
            ),
            Some(format!(
                "Creates a subagent from a template in {folder} and opens it."
            )),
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

struct SubagentListWidget;

impl SettingsWidget for SubagentListWidget {
    type View = SubagentsPageView;

    fn search_terms(&self) -> &str {
        "agent workspace subagents list edit errors results"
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
        if subagents.sources().is_empty() {
            column.add_child(secondary_text(
                "No subagents yet. Use \"New subagent\" to create one.".to_owned(),
                appearance,
            ));
        }
        for (source, mouse_state) in subagents.sources().iter().zip(view.edit_buttons.iter()) {
            let description = if source.is_valid() {
                result_summary(subagents.results().iter().filter(|result| {
                    result.subagent == source.name && result.scope != PLUGIN_INSTALL_SCOPE
                }))
            } else {
                format!("Not synced: {}", source.errors.join("; "))
            };
            column.add_child(render_body_item::<SubagentsPageAction>(
                source.name.clone(),
                None,
                LocalOnlyIconState::Hidden,
                ToggleState::Enabled,
                appearance,
                action_button(
                    "Edit",
                    mouse_state.clone(),
                    false,
                    appearance,
                    SubagentsPageAction::EditSubagent(source.path.clone()),
                ),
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
