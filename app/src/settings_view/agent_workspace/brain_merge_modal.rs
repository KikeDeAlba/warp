//! Inline brain picker of the Brains page: "Merge into…" for a brain and "Assign to…" for a
//! pending note.

use warpui::elements::{
    Border, Container, CornerRadius, CrossAxisAlignment, Element, Flex, MouseStateHandle,
    ParentElement, Radius, Text, Wrap,
};
use warpui::ui_components::button::ButtonVariant;
use warpui::ui_components::components::UiComponent;
use warpui::{AppContext, Entity, SingletonEntity, TypedActionView, View, ViewContext};

use super::brains_page::render_button;
use crate::agent_workspace::brains::sharing::{Sharing, SharingSnapshot};
use crate::agent_workspace::ids::BrainName;
use crate::appearance::Appearance;
use crate::settings_view::settings_page::CONTENT_FONT_SIZE;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainPickerPurpose {
    /// Merge `from` into the picked brain; `from` is deleted.
    Merge { from: BrainName },
    /// Assign a pending note to the picked brain.
    Assign { pending_id: String, label: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BrainPickerEvent {
    Picked {
        purpose: BrainPickerPurpose,
        brain: BrainName,
        share: bool,
    },
    Cancel,
}

#[derive(Clone, Debug)]
pub enum BrainPickerAction {
    Select(usize),
    ToggleConsent,
    Confirm,
    Cancel,
}

struct PickerOption {
    brain: BrainName,
    suggested: bool,
    sharing: Sharing,
    mouse_state: MouseStateHandle,
}

pub fn pick_share(sharing: Sharing, consented: bool) -> Option<bool> {
    sharing
        .allows(consented)
        .then(|| sharing.share_flag(consented))
}

/// Brains a picker offers: suggested brains first, then the rest, never `exclude`.
pub fn picker_options(
    known: &[BrainName],
    suggested: &[BrainName],
    exclude: Option<&BrainName>,
) -> Vec<(BrainName, bool)> {
    let mut options: Vec<(BrainName, bool)> = Vec::new();
    for brain in suggested.iter().chain(known) {
        if Some(brain) == exclude || options.iter().any(|(option, _)| option == brain) {
            continue;
        }
        options.push((brain.clone(), suggested.contains(brain)));
    }
    options
}

pub struct BrainPickerModal {
    purpose: Option<BrainPickerPurpose>,
    options: Vec<PickerOption>,
    selected: Option<usize>,
    consented: bool,
    consent_checkbox: MouseStateHandle,
    confirm_button: MouseStateHandle,
    cancel_button: MouseStateHandle,
}

impl BrainPickerModal {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        Self {
            purpose: None,
            options: Vec::new(),
            selected: None,
            consented: false,
            consent_checkbox: MouseStateHandle::default(),
            confirm_button: MouseStateHandle::default(),
            cancel_button: MouseStateHandle::default(),
        }
    }

    pub fn open(
        &mut self,
        purpose: BrainPickerPurpose,
        known: &[BrainName],
        suggested: &[BrainName],
        sharing: &SharingSnapshot,
        ctx: &mut ViewContext<Self>,
    ) {
        let exclude = match &purpose {
            BrainPickerPurpose::Merge { from } => Some(from.clone()),
            BrainPickerPurpose::Assign { .. } => None,
        };
        self.options = picker_options(known, suggested, exclude.as_ref())
            .into_iter()
            .map(|(brain, suggested)| PickerOption {
                sharing: sharing.sharing(brain.as_str()),
                brain,
                suggested,
                mouse_state: MouseStateHandle::default(),
            })
            .collect();
        self.selected = None;
        self.consented = false;
        self.purpose = Some(purpose);
        ctx.notify();
    }

    fn pick(&mut self, index: usize, ctx: &mut ViewContext<Self>) {
        let (Some(purpose), Some(option)) = (&self.purpose, self.options.get(index)) else {
            return;
        };
        let Some(share) = pick_share(option.sharing, self.consented) else {
            return;
        };
        ctx.emit(BrainPickerEvent::Picked {
            purpose: purpose.clone(),
            brain: option.brain.clone(),
            share,
        });
    }

    fn selected_option(&self) -> Option<&PickerOption> {
        self.selected.and_then(|index| self.options.get(index))
    }
}

impl Entity for BrainPickerModal {
    type Event = BrainPickerEvent;
}

impl TypedActionView for BrainPickerModal {
    type Action = BrainPickerAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            BrainPickerAction::Select(index) => {
                let needs_consent = self
                    .options
                    .get(*index)
                    .is_some_and(|option| option.sharing.needs_consent());
                match self.purpose {
                    Some(BrainPickerPurpose::Assign { .. }) if !needs_consent => {
                        self.consented = false;
                        self.pick(*index, ctx);
                    }
                    Some(_) => {
                        self.selected = Some(*index);
                        self.consented = false;
                        ctx.notify();
                    }
                    None => {}
                }
            }
            BrainPickerAction::ToggleConsent => {
                self.consented = !self.consented;
                ctx.notify();
            }
            BrainPickerAction::Confirm => {
                if let Some(index) = self.selected {
                    self.pick(index, ctx);
                }
            }
            BrainPickerAction::Cancel => ctx.emit(BrainPickerEvent::Cancel),
        }
    }
}

impl View for BrainPickerModal {
    fn ui_name() -> &'static str {
        "BrainPickerModal"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);
        let theme = appearance.theme();
        let text = |content: String| {
            Text::new(content, appearance.ui_font_family(), CONTENT_FONT_SIZE)
                .with_color(theme.active_ui_text_color().into())
                .finish()
        };
        let heading = match &self.purpose {
            Some(BrainPickerPurpose::Merge { from }) => format!("Merge {from} into…"),
            Some(BrainPickerPurpose::Assign { label, .. }) => format!("Assign \"{label}\" to…"),
            None => String::new(),
        };

        let mut column = Flex::column()
            .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
            .with_spacing(8.)
            .with_child(text(heading));

        if self.options.is_empty() {
            column.add_child(text("No other brains".to_owned()));
        } else {
            let mut options = Wrap::row().with_spacing(6.).with_run_spacing(6.);
            for (index, option) in self.options.iter().enumerate() {
                let marked = option.sharing.destination_label(option.brain.as_str());
                let label = if option.suggested {
                    format!("{marked} (suggested)")
                } else {
                    marked
                };
                let variant = if self.selected == Some(index) {
                    ButtonVariant::Accent
                } else {
                    ButtonVariant::Secondary
                };
                options.add_child(render_button(
                    appearance,
                    &label,
                    variant,
                    option.mouse_state.clone(),
                    Some(BrainPickerAction::Select(index)),
                ));
            }
            column.add_child(options.finish());
        }

        if let (Some(BrainPickerPurpose::Merge { from }), Some(selected)) = (
            &self.purpose,
            self.selected.and_then(|index| self.options.get(index)),
        ) {
            column.add_child(text(format!(
                "All notes and rules of {from} move to {} and {from} is deleted.",
                selected.brain
            )));
        }

        let selected = self.selected_option();
        if let Some(option) = selected
            && let Some(message) = option.sharing.consent_message(option.brain.as_str())
        {
            column.add_child(text(message));
            column.add_child(
                appearance
                    .ui_builder()
                    .checkbox(self.consent_checkbox.clone(), Some(12.))
                    .with_label(
                        appearance
                            .ui_builder()
                            .span(option.sharing.consent_checkbox_label()),
                    )
                    .check(self.consented)
                    .build()
                    .on_click(|ctx, _, _| {
                        ctx.dispatch_typed_action(BrainPickerAction::ToggleConsent)
                    })
                    .finish(),
            );
        }
        let can_confirm =
            selected.is_some_and(|option| pick_share(option.sharing, self.consented).is_some());
        let confirm_label = match &self.purpose {
            Some(BrainPickerPurpose::Merge { .. }) => Some("Merge"),
            Some(BrainPickerPurpose::Assign { .. }) if selected.is_some() => Some("Assign"),
            Some(BrainPickerPurpose::Assign { .. }) | None => None,
        };
        let mut buttons = Flex::row().with_spacing(8.);
        if let Some(label) = confirm_label {
            buttons.add_child(render_button(
                appearance,
                label,
                ButtonVariant::Accent,
                self.confirm_button.clone(),
                can_confirm.then_some(BrainPickerAction::Confirm),
            ));
        }
        buttons.add_child(render_button(
            appearance,
            "Cancel",
            ButtonVariant::Secondary,
            self.cancel_button.clone(),
            Some(BrainPickerAction::Cancel),
        ));
        column.add_child(buttons.finish());

        Container::new(column.finish())
            .with_uniform_padding(12.)
            .with_margin_bottom(12.)
            .with_border(Border::all(1.).with_border_fill(theme.outline()))
            .with_corner_radius(CornerRadius::with_all(Radius::Pixels(6.)))
            .finish()
    }
}

#[cfg(test)]
#[path = "brain_merge_modal_tests.rs"]
mod tests;
