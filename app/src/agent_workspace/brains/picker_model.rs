use super::lifecycle;
use crate::agent_workspace::gaze::types::Brain;
use crate::agent_workspace::ids::BrainName;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PickerBrain {
    pub name: BrainName,
    pub title: Option<String>,
    pub notes: u64,
    pub rules: u64,
    pub shared: bool,
}

impl PickerBrain {
    fn unlisted(name: BrainName) -> Self {
        Self {
            name,
            title: None,
            notes: 0,
            rules: 0,
            shared: false,
        }
    }

    pub fn matches(&self, query: &str) -> bool {
        let query = query.trim().to_lowercase();
        if query.is_empty() {
            return true;
        }
        self.name.as_str().to_lowercase().contains(&query)
            || self
                .title
                .as_deref()
                .is_some_and(|title| title.to_lowercase().contains(&query))
    }

    pub fn counts_label(&self) -> String {
        counts_label(self.notes, self.rules)
    }
}

pub fn counts_label(notes: u64, rules: u64) -> String {
    let plural = |count: u64, one: &str, many: &str| {
        if count == 1 {
            format!("{count} {one}")
        } else {
            format!("{count} {many}")
        }
    };
    format!(
        "{} · {}",
        plural(notes, "note", "notes"),
        plural(rules, "rule", "rules")
    )
}

pub fn picker_brains(known: &[Brain], selected: &[BrainName]) -> Vec<PickerBrain> {
    let mut brains: Vec<PickerBrain> = known
        .iter()
        .filter_map(|brain| {
            let name = BrainName::new(brain.name.as_str()).ok()?;
            Some(PickerBrain {
                name,
                title: brain.title.clone().filter(|title| !title.trim().is_empty()),
                notes: brain.notes,
                rules: brain.rules,
                shared: brain.shared,
            })
        })
        .collect();
    for name in selected {
        if !brains.iter().any(|brain| &brain.name == name) {
            brains.push(PickerBrain::unlisted(name.clone()));
        }
    }
    brains
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusMove {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchEnter {
    Toggle,
    FocusFirst,
    Submit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickerState {
    known: Vec<Brain>,
    brains: Vec<PickerBrain>,
    selected: Vec<BrainName>,
    query: String,
    focus: Option<usize>,
}

impl PickerState {
    pub fn new(known: &[Brain], selected: &[BrainName]) -> Self {
        let mut state = Self::default();
        state.reset(known, selected);
        state
    }

    pub fn reset(&mut self, known: &[Brain], selected: &[BrainName]) {
        self.known = known.to_vec();
        self.selected = dedup(selected);
        self.rebuild();
    }

    pub fn set_known(&mut self, known: &[Brain]) {
        self.known = known.to_vec();
        self.rebuild();
    }

    pub fn set_selected(&mut self, selected: &[BrainName]) {
        self.selected = dedup(selected);
        self.rebuild();
    }

    fn rebuild(&mut self) {
        self.brains = picker_brains(&self.known, &self.selected);
        self.clamp_focus();
    }

    pub fn brains(&self) -> &[PickerBrain] {
        &self.brains
    }

    pub fn selected(&self) -> &[BrainName] {
        &self.selected
    }

    pub fn is_selected(&self, brain: &BrainName) -> bool {
        self.selected.contains(brain)
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn set_query(&mut self, query: &str) {
        if self.query == query {
            return;
        }
        self.query = query.to_owned();
        self.focus = None;
    }

    pub fn visible(&self) -> Vec<&PickerBrain> {
        self.brains
            .iter()
            .filter(|brain| brain.matches(&self.query))
            .collect()
    }

    pub fn focus(&self) -> Option<usize> {
        self.focus
    }

    pub fn focused_brain(&self) -> Option<BrainName> {
        let index = self.focus?;
        self.visible().get(index).map(|brain| brain.name.clone())
    }

    pub fn set_focus(&mut self, focus: Option<usize>) {
        self.focus = focus;
        self.clamp_focus();
    }

    fn clamp_focus(&mut self) {
        let len = self.visible().len();
        if self.focus.is_some_and(|index| index >= len) {
            self.focus = len.checked_sub(1);
        }
    }

    pub fn toggle(&mut self, brain: &BrainName) -> bool {
        if !self.brains.iter().any(|candidate| &candidate.name == brain) {
            return false;
        }
        self.selected = lifecycle::toggle(&self.selected, brain);
        true
    }

    pub fn toggle_focused(&mut self) -> bool {
        let target = match self.focus {
            Some(_) => self.focused_brain(),
            None => match self.visible().as_slice() {
                [only] => Some(only.name.clone()),
                _ => None,
            },
        };
        target.is_some_and(|brain| self.toggle(&brain))
    }

    pub fn search_enter(&self) -> SearchEnter {
        if self.query.trim().is_empty() {
            return SearchEnter::Submit;
        }
        if self.focus.is_some() {
            return SearchEnter::Toggle;
        }
        match self.visible().len() {
            0 => SearchEnter::Submit,
            1 => SearchEnter::Toggle,
            _ => SearchEnter::FocusFirst,
        }
    }

    pub fn clear(&mut self) -> bool {
        if self.selected.is_empty() {
            return false;
        }
        self.selected.clear();
        true
    }

    pub fn move_focus(&mut self, direction: FocusMove, columns: usize) -> Option<usize> {
        let columns = columns.max(1);
        let len = self.visible().len();
        if len == 0 {
            self.focus = None;
            return None;
        }
        let last = len - 1;
        self.focus = match (self.focus, direction) {
            (None, FocusMove::Down | FocusMove::Right) => Some(0),
            (None, FocusMove::Up | FocusMove::Left) => None,
            (Some(0), FocusMove::Left) => None,
            (Some(index), FocusMove::Left) => Some(index - 1),
            (Some(index), FocusMove::Right) => Some((index + 1).min(last)),
            (Some(index), FocusMove::Up) => index.checked_sub(columns),
            (Some(index), FocusMove::Down) => {
                if index + columns <= last {
                    Some(index + columns)
                } else if index / columns < last / columns {
                    Some(last)
                } else {
                    Some(index)
                }
            }
        };
        self.focus
    }
}

fn dedup(brains: &[BrainName]) -> Vec<BrainName> {
    let mut unique: Vec<BrainName> = Vec::with_capacity(brains.len());
    for brain in brains {
        if !unique.contains(brain) {
            unique.push(brain.clone());
        }
    }
    unique
}

#[cfg(test)]
#[path = "picker_model_tests.rs"]
mod tests;
