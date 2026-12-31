//! Dropdown (F484): at most one open, whatever the screen. It closes on a
//! choice, on Escape before anything else, on a click outside, on any other
//! action, and when a window or a panel opens or closes around it. What it
//! offers comes from the view that builds it (`view/select.rs`).

use std::mem::{Discriminant, discriminant};

use super::super::command::Command;
use super::super::intent::{Intent, LauncherTab, SelectId, SelectIntent, SelectOpening};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::AppModel;
use super::launcher::Step;
use super::message_menu::keeps_menu;

/// The open dropdown, if any.
#[derive(Debug, Clone, Default)]
pub(crate) struct SelectMenu {
    open: Option<OpenSelect>,
}

#[derive(Debug, Clone)]
struct OpenSelect {
    list: SelectOpening,
    highlighted: Option<usize>,
    number: u64,
    over: Surroundings,
}

/// What is open on screen besides the dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Surroundings {
    modal: bool,
    form: bool,
    panel: Option<Discriminant<Panel>>,
    /// A question over the administration page.
    question: bool,
    launcher: Option<(LauncherTab, Step)>,
}

impl SelectMenu {
    /// Number of the opening in progress.
    pub(crate) fn number(&self) -> Option<u64> {
        self.open.as_ref().map(|open| open.number)
    }

    /// Which one is open.
    pub(super) fn id(&self) -> Option<&SelectId> {
        self.open.as_ref().map(|open| &open.list.id)
    }

    /// Closes it: what it was about is no longer on screen.
    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// Highlighted place of dropdown `id`, if it is the open one and still
    /// offers `choices`.
    pub(crate) fn highlighted(
        &self,
        id: &SelectId,
        choices: &[Option<Intent>],
    ) -> Option<Option<usize>> {
        self.open
            .as_ref()
            .filter(|open| open.list.id == *id && open.list.choices == choices)
            .map(|open| open.highlighted)
    }
}

impl OpenSelect {
    /// Can the value at this place be chosen?
    fn offers(&self, place: usize) -> bool {
        matches!(self.list.choices.get(place), Some(Some(_)))
    }

    /// Moves the highlight to the next value that can be chosen, without going
    /// past the ends; from nothing, the first one downwards, the last upwards.
    fn step(&mut self, action: Arrow) {
        let count = self.list.choices.len();
        let next = match (action, self.highlighted) {
            (Arrow::Previous, from) => {
                let mut above = (0..from.unwrap_or(count)).rev();
                above.find(|place| self.offers(*place))
            }
            (Arrow::Next, from) => {
                let mut below = from.map_or(0, |place| place + 1)..count;
                below.find(|place| self.offers(*place))
            }
        };
        self.highlighted = next.or(self.highlighted);
    }
}

#[derive(Clone, Copy)]
enum Arrow {
    Previous,
    Next,
}

impl AppModel {
    /// A choice, by a click or Enter, becomes the action of the value: it
    /// then goes the same way as if a button had sent it, and the dropdown
    /// is closed. Without a value to choose, the action stays as it is.
    pub(super) fn resolve_choice(&mut self, intent: Intent) -> Intent {
        let Some(open) = &self.select.open else {
            return intent;
        };
        let place = match intent {
            Intent::Select(SelectIntent::Choose(place)) => Some(place),
            Intent::Select(SelectIntent::Confirm) => open.highlighted,
            _ => return intent,
        };
        match place.and_then(|place| open.list.choices.get(place).cloned().flatten()) {
            Some(choice) => {
                self.select.open = None;
                choice
            }
            None => intent,
        }
    }

    /// Before any action: the open dropdown closes, except for its own
    /// actions and what is not a gesture of the user. Escape that closes it
    /// does nothing else, whatever is open under it. `true` if the action is
    /// used up.
    pub(super) fn select_takes(&mut self, intent: &Intent) -> bool {
        let keeps = match intent {
            Intent::Select(_) => true,
            Intent::MessageMenu(_) => false,
            other => keeps_menu(other),
        };
        if keeps || self.select.open.take().is_none() {
            return false;
        }
        *intent == Intent::Cancel
    }

    pub(super) fn select_intent(&mut self, action: SelectIntent) -> Vec<Command> {
        match action {
            SelectIntent::Open(list) => self.open_select(list),
            SelectIntent::Close => self.select.open = None,
            SelectIntent::Previous => self.step_select(Arrow::Previous),
            SelectIntent::Next => self.step_select(Arrow::Next),
            SelectIntent::Highlight(place) => {
                if let Some(open) = &mut self.select.open
                    && open.offers(place)
                {
                    open.highlighted = Some(place);
                }
            }
            // Nothing to choose: see `resolve_choice`.
            SelectIntent::Choose(_) | SelectIntent::Confirm => {}
        }
        Vec::new()
    }

    /// The highlight starts on the current value, unless it can no longer be
    /// chosen. An empty list does not open.
    fn open_select(&mut self, list: SelectOpening) {
        if list.choices.is_empty() {
            return;
        }
        self.reacting.close_picker();
        let mut open = OpenSelect {
            highlighted: None,
            list,
            number: self.revisions.next(),
            over: self.surroundings(),
        };
        open.highlighted = open.list.current.filter(|place| open.offers(*place));
        self.select.open = Some(open);
    }

    fn step_select(&mut self, arrow: Arrow) {
        if let Some(open) = &mut self.select.open {
            open.step(arrow);
        }
    }

    fn surroundings(&self) -> Surroundings {
        Surroundings {
            modal: self.modals.front().is_some(),
            form: self.form.is_some(),
            panel: self.panel.as_ref().map(discriminant),
            question: matches!(&self.panel, Some(Panel::Admin(admin)) if admin.question.is_some()),
            launcher: self.launcher.as_ref().map(|open| (open.tab, open.step)),
        }
    }

    /// After an action or an event: the menus whose place is gone close.
    pub(super) fn settle_menus(&mut self, states: &dyn ServerStates) {
        self.settle_message_menu(states);
        let over = self.surroundings();
        self.select.open.take_if(|open| open.over != over);
    }
}
