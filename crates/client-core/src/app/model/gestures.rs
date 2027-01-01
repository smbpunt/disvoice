//! The pencil and the two presses in the model (F568 to F570): one name
//! changed in place and one target waiting, in the whole application. The
//! rules are those of [`InlineEdit`] and [`Arming`]; here, each target says
//! where it is on screen, what its name may be and who saves it.

mod admin;
mod members;
mod names;
mod roles;
mod waits;

use std::ops::ControlFlow;
use std::time::Duration;

use super::super::arming::{ArmTarget, Arming, Press};
use super::super::command::Command;
use super::super::inline_edit::EditTarget;
use super::super::inline_edit::InlineEdit;
use super::super::intent::{Field, GestureIntent, Intent};
use super::super::states::ServerStates;
use super::message_menu::keeps_menu;
use super::{AppModel, Screen};
use crate::i18n::GestureLabel;

/// The open name field, and what waits for its second press.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Gestures {
    pub(crate) edit: Option<InlineEdit>,
    /// The nickname in the field is that of the card, not of a row under it.
    on_card: bool,
    pub(crate) arming: Arming,
}

/// Where the row of a name stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// On screen, nothing over it.
    Shown,
    /// Another screen, or something over it.
    Hidden,
    /// It no longer exists.
    Gone,
    /// It is there, and I may no longer change it.
    Refused,
}

impl AppModel {
    /// Before any action: what the gestures take for themselves
    /// (`Break`, with its effects), the others going on. A second press goes
    /// on as the action it confirms; Escape closes the field, then what
    /// waits, before anything else; any other action of the user gives up
    /// what waits. A first press, a press elsewhere close no menu.
    pub(super) fn take_gesture(
        &mut self,
        intent: Intent,
        states: &dyn ServerStates,
    ) -> ControlFlow<Vec<Command>, Intent> {
        // The open dropdown is what Escape closes first (F578).
        if intent == Intent::Cancel && self.select.number().is_some() {
            return ControlFlow::Continue(intent);
        }
        self.forget_gif_refusal(&intent);
        let editing = self.gestures.edit.is_some();
        let mut done = match intent {
            Intent::Gesture(GestureIntent::Arm(target)) => return self.press(target, states),
            Intent::Gesture(GestureIntent::Disarm(target)) => {
                let now = self.storage.clock.now();
                if self.gestures.arming.target(now) == Some(&target) {
                    self.gestures.arming.give_up(now);
                }
                Vec::new()
            }
            Intent::Gesture(GestureIntent::LeaveName(target)) => {
                match self.gestures.edit.as_ref() {
                    Some(edit) if edit.target == target => self.leave_name(),
                    Some(_) | None => Vec::new(),
                }
            }
            Intent::Edit(Field::Rename, text) if editing => {
                if let Some(edit) = self.gestures.edit.as_mut() {
                    edit.typed(text);
                }
                Vec::new()
            }
            Intent::Submit(Field::Rename) if editing => self.enter_name(),
            // A window over the card of the name closes first.
            Intent::Cancel if editing && self.nothing_over_the_panel() => {
                self.gestures.edit = None;
                Vec::new()
            }
            // A field of the page goes before what waits (F578).
            Intent::Cancel if self.arming_ends_in().is_some() && self.close_page_field() => {
                Vec::new()
            }
            other => {
                let waited =
                    !keeps_menu(&other) && self.gestures.arming.give_up(self.storage.clock.now());
                if !waited || other != Intent::Cancel {
                    return ControlFlow::Continue(other);
                }
                Vec::new()
            }
        };
        // What waited for the end of the field.
        done.extend(self.renew_admin_gifs());
        ControlFlow::Break(done)
    }

    /// A press on what asks twice, where its action is possible.
    fn press(
        &mut self,
        target: ArmTarget,
        states: &dyn ServerStates,
    ) -> ControlFlow<Vec<Command>, Intent> {
        let confirmed = target.confirmed();
        if !self.accepts(&confirmed) || !self.can_wait(&target, states) {
            return ControlFlow::Break(Vec::new());
        }
        let now = self.storage.clock.now();
        match self.gestures.arming.press(target, now) {
            Press::Confirmed => ControlFlow::Continue(confirmed),
            Press::Armed | Press::TooSoon => ControlFlow::Break(Vec::new()),
        }
    }

    /// Is the open panel in front of everything?
    pub(super) fn nothing_over_the_panel(&self) -> bool {
        self.modals.front().is_none() && self.form.is_none() && self.launcher.is_none()
    }

    /// Time left before what waits goes back to normal: the screen is then
    /// drawn again.
    pub(crate) fn arming_ends_in(&self) -> Option<Duration> {
        self.gestures.arming.ends_in(self.storage.clock.now())
    }

    /// Is the keyboard for a name changed in place?
    pub(super) fn types_a_name(&self) -> bool {
        let edit = self.gestures.edit.as_ref();
        edit.is_some_and(InlineEdit::has_keyboard)
    }

    /// What [`AppModel::take_gesture`] lets go on: the pencil.
    pub(super) fn gesture_intent(
        &mut self,
        action: GestureIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            GestureIntent::EditName(target) => self.edit_name(target, states),
            GestureIntent::LeaveName(_) | GestureIntent::Arm(_) | GestureIntent::Disarm(_) => {
                Vec::new()
            }
        }
    }

    /// After an action or an event: a field whose row is no longer on screen
    /// is left, one whose row no longer exists closes and says so; what
    /// waited for a second press and is gone waits no more.
    pub(super) fn settle_gestures(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let now = self.storage.clock.now();
        let waits = self.gestures.arming.target(now);
        if waits.is_some_and(|target| !self.can_wait(target, states)) {
            self.gestures.arming.give_up(now);
        }
        let Some(edit) = self.gestures.edit.as_ref() else {
            return Vec::new();
        };
        let mut commands = match self.name_row(&edit.target, states) {
            Row::Shown => return Vec::new(),
            Row::Hidden => self.drop_name(),
            row @ (Row::Gone | Row::Refused) => {
                // Its request answers for itself.
                if !edit.is_sent() {
                    let group = matches!(edit.target, EditTarget::Group(..));
                    self.say(|_| match row {
                        Row::Refused if group => GestureLabel::GroupNameRefused,
                        Row::Refused => GestureLabel::NameRefused,
                        Row::Gone | Row::Shown | Row::Hidden => GestureLabel::NameGone,
                    });
                }
                self.gestures.edit = None;
                Vec::new()
            }
        };
        commands.extend(self.renew_admin_gifs());
        commands
    }

    /// "Your servers" on screen, nothing over it.
    fn servers_page_in_front(&self) -> bool {
        self.screen == Screen::Servers
            && self.modals.front().is_none()
            && self.form.is_none()
            && self.panel.is_none()
            && self.launcher.is_none()
    }
}
