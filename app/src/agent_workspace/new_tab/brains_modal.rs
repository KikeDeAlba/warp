//! Multi-selection of the brains a new agent tab starts with, opened from the new-tab chooser.

use warpui::elements::{
    Container, CrossAxisAlignment, Element, Flex, MouseStateHandle, ParentElement, Text, Wrap,
};
use warpui::keymap::FixedBinding;
use warpui::keymap::macros::*;
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::UiComponent as _;
use warpui::{
    AppContext, Entity, FocusContext, SingletonEntity as _, TypedActionView, View, ViewContext,
};

use super::LaunchSpec;
use crate::agent_workspace::gaze::types::Brain;
use crate::agent_workspace::ids::BrainName;
use crate::appearance::Appearance;

pub const NO_MEMORY_LABEL: &str = "None (no memory)";

pub fn init(app: &mut AppContext) {
    app.register_fixed_bindings(vec![
        FixedBinding::new(
            "escape",
            BrainsLaunchAction::Cancel,
            id!("AgentWorkspaceBrainsLaunchModal"),
        ),
        FixedBinding::new(
            "enter",
            BrainsLaunchAction::Launch,
            id!("AgentWorkspaceBrainsLaunchModal"),
        ),
    ]);
}

/// Brains the modal offers: known brains in gaze's order, then default brains gaze did not list.
pub fn brain_options(known: &[Brain], defaults: &[BrainName]) -> Vec<BrainName> {
    let mut options: Vec<BrainName> = known
        .iter()
        .filter_map(|brain| BrainName::new(brain.name.as_str()).ok())
        .collect();
    for brain in defaults {
        if !options.contains(brain) {
            options.push(brain.clone());
        }
    }
    options
}

/// Toggles `brain` in `selected`, keeping the options order.
pub fn toggle_selection(
    options: &[BrainName],
    selected: &[BrainName],
    brain: &BrainName,
) -> Vec<BrainName> {
    options
        .iter()
        .filter(|option| {
            let was_selected = selected.contains(option);
            if *option == brain {
                !was_selected
            } else {
                was_selected
            }
        })
        .cloned()
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainsLaunchEvent {
    Launch(LaunchSpec),
    Cancel,
}

#[derive(Clone, Debug)]
pub enum BrainsLaunchAction {
    Toggle(usize),
    ClearAll,
    Launch,
    Cancel,
}

struct BrainOption {
    brain: BrainName,
    mouse_state: MouseStateHandle,
}

pub struct BrainsLaunchModal {
    spec: Option<LaunchSpec>,
    options: Vec<BrainOption>,
    selected: Vec<BrainName>,
    none_button: MouseStateHandle,
    launch_button: MouseStateHandle,
    cancel_button: MouseStateHandle,
}

impl BrainsLaunchModal {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        Self {
            spec: None,
            options: Vec::new(),
            selected: Vec::new(),
            none_button: MouseStateHandle::default(),
            launch_button: MouseStateHandle::default(),
            cancel_button: MouseStateHandle::default(),
        }
    }

    /// Prepares the modal for `spec` with the default brains preselected.
    pub fn open(
        &mut self,
        spec: LaunchSpec,
        known: &[Brain],
        defaults: &[BrainName],
        ctx: &mut ViewContext<Self>,
    ) {
        let options = brain_options(known, defaults);
        self.selected = options
            .iter()
            .filter(|brain| defaults.contains(brain))
            .cloned()
            .collect();
        self.options = options
            .into_iter()
            .map(|brain| BrainOption {
                brain,
                mouse_state: MouseStateHandle::default(),
            })
            .collect();
        self.spec = Some(spec);
        ctx.focus_self();
        ctx.notify();
    }

    fn option_names(&self) -> Vec<BrainName> {
        self.options
            .iter()
            .map(|option| option.brain.clone())
            .collect()
    }

    fn launch(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(spec) = self.spec.take() else {
            return;
        };
        ctx.emit(BrainsLaunchEvent::Launch(LaunchSpec {
            brains: Some(self.selected.clone()),
            ..spec
        }));
    }
}

impl Entity for BrainsLaunchModal {
    type Event = BrainsLaunchEvent;
}

impl TypedActionView for BrainsLaunchModal {
    type Action = BrainsLaunchAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainsLaunchAction::Toggle(index) => {
                let Some(brain) = self.options.get(*index).map(|option| option.brain.clone())
                else {
                    return;
                };
                self.selected = toggle_selection(&self.option_names(), &self.selected, &brain);
                ctx.notify();
            }
            BrainsLaunchAction::ClearAll => {
                self.selected.clear();
                ctx.notify();
            }
            BrainsLaunchAction::Launch => self.launch(ctx),
            BrainsLaunchAction::Cancel => {
                self.spec = None;
                ctx.emit(BrainsLaunchEvent::Cancel);
            }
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

fn toggle_variant(selected: bool) -> ButtonVariant {
    if selected {
        ButtonVariant::Accent
    } else {
        ButtonVariant::Secondary
    }
}

impl View for BrainsLaunchModal {
    fn ui_name() -> &'static str {
        "AgentWorkspaceBrainsLaunchModal"
    }

    fn on_focus(&mut self, focus_ctx: &FocusContext, ctx: &mut ViewContext<Self>) {
        if focus_ctx.is_self_focused() {
            ctx.focus_self();
        }
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let font_size = appearance.ui_builder().ui_font_size();
        let text = |content: &str| {
            Text::new(content.to_owned(), appearance.ui_font_family(), font_size)
                .with_color(theme.active_ui_text_color().into())
                .finish()
        };

        let mut options = Wrap::row().with_spacing(6.).with_run_spacing(6.);
        options.add_child(button(
            appearance,
            NO_MEMORY_LABEL,
            toggle_variant(self.selected.is_empty()),
            self.none_button.clone(),
            BrainsLaunchAction::ClearAll,
        ));
        for (index, option) in self.options.iter().enumerate() {
            options.add_child(button(
                appearance,
                option.brain.as_str(),
                toggle_variant(self.selected.contains(&option.brain)),
                option.mouse_state.clone(),
                BrainsLaunchAction::Toggle(index),
            ));
        }

        let buttons = Flex::row()
            .with_spacing(8.)
            .with_child(button(
                appearance,
                "Launch",
                ButtonVariant::Accent,
                self.launch_button.clone(),
                BrainsLaunchAction::Launch,
            ))
            .with_child(button(
                appearance,
                "Cancel",
                ButtonVariant::Secondary,
                self.cancel_button.clone(),
                BrainsLaunchAction::Cancel,
            ))
            .finish();

        Container::new(
            Flex::column()
                .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
                .with_spacing(12.)
                .with_child(text("Brains for this tab"))
                .with_child(options.finish())
                .with_child(buttons)
                .finish(),
        )
        .with_uniform_padding(16.)
        .finish()
    }
}

#[cfg(test)]
#[path = "brains_modal_tests.rs"]
mod tests;
