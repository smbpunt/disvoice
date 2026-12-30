//! The pencil and the two presses in the model (F568 to F570): one name
//! changed in place and one target waiting, in the whole application. The
//! rules are those of [`InlineEdit`] and [`Arming`]; here, each target says
//! where it is on screen, what its name may be and who saves it.

use std::ops::ControlFlow;
use std::time::Duration;

use disvoice_protocol::{ChannelId, ClientMessage, DirectRequest};

use super::super::arming::{ArmTarget, Arming, Press};
use super::super::command::{Command, Purpose};
use super::super::focus::{FocusArrival, FocusMove, Form};
use super::super::inline_edit::{EditTarget, InlineEdit, Judged, Outcome, Settled};
use super::super::intent::{Field, GestureIntent, Intent};
use super::super::library::FolderName;
use super::super::states::ServerStates;
use super::admin::names as place_names;
use super::groups::{manager_only, parse_name};
use super::message_menu::keeps_menu;
use super::profile::link_shown;
use super::{AppModel, Screen};
use crate::i18n::{ConnectionText, GestureLabel, GroupLabel, LibraryLabel, Translated};
use crate::servers::{RequestError, ServerId};

/// The open name field, and what waits for its second press.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Gestures {
    pub(crate) edit: Option<InlineEdit>,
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
        let editing = self.gestures.edit.is_some();
        let done = match intent {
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
            Intent::Cancel if editing => {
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

    /// Is the target there, on screen, with nothing over it?
    fn can_wait(&self, target: &ArmTarget, states: &dyn ServerStates) -> bool {
        match target {
            ArmTarget::Folder(folder) => {
                self.shelf.menu == Some(*folder)
                    && self.servers_page_in_front()
                    && self.shelf.library.folder(*folder).is_some()
            }
            ArmTarget::ProfileLink(server, link) => {
                self.modals.front().is_none()
                    && self.form.is_none()
                    && self.launcher.is_none()
                    && link_shown(self.panel.as_ref(), *server, link)
            }
            ArmTarget::Place(server, target) => self.may_change_place(*server, *target, states),
        }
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

    /// The pencil: the field opens on the name, its text selected. The one
    /// that was open is left.
    pub(super) fn edit_name(
        &mut self,
        target: EditTarget,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let commands = self.drop_name();
        if let Some(name) = self.name_of(target, states) {
            self.gestures.edit = Some(InlineEdit::open(target, &name, &mut self.revisions));
            self.focus_moved = Some(FocusMove {
                form: Form::InlineEdit,
                field: Field::Rename,
                revision: self.revisions.next(),
                arrival: FocusArrival::Opened,
            });
        }
        commands
    }

    /// The name to change, where I may change it.
    fn name_of(&self, target: EditTarget, states: &dyn ServerStates) -> Option<String> {
        match target {
            EditTarget::Folder(folder) => {
                let folder = self.shelf.library.folder(folder)?;
                Some(folder.name.as_str().to_owned())
            }
            EditTarget::Group(server, channel) => {
                (self.managed(channel, states) == Some(server)).then_some(())?;
                let group = states.state(server)?.conversations().get(channel)?;
                Some(group.name().map(ToString::to_string).unwrap_or_default())
            }
            EditTarget::Place(server, place) => self.place_to_rename(server, place, states),
        }
    }

    /// What is typed, as it would be saved.
    fn judged(edit: &InlineEdit) -> Judged {
        let typed = edit.text.text();
        match edit.target {
            EditTarget::Folder(_) => match FolderName::new(typed) {
                Ok(name) => Ok(name.as_str().to_owned()),
                Err(_) => Err(Translated::new(|lang| {
                    LibraryLabel::FolderNameInvalid.text(lang).to_owned()
                })),
            },
            EditTarget::Group(..) => match parse_name(typed) {
                Ok(name) => Ok(name.map(|name| name.to_string()).unwrap_or_default()),
                Err(()) => Err(Translated::new(|lang| {
                    GroupLabel::NameInvalid.text(lang).to_owned()
                })),
            },
            EditTarget::Place(_, place) => place_names::judged(place, typed),
        }
    }

    /// Enter in the field.
    fn enter_name(&mut self) -> Vec<Command> {
        self.end_name(InlineEdit::enter)
    }

    /// Press out of the field.
    fn leave_name(&mut self) -> Vec<Command> {
        self.end_name(InlineEdit::leave)
    }

    /// The field leaves the screen, whatever is on its way: a refusal then
    /// goes to the banner.
    fn drop_name(&mut self) -> Vec<Command> {
        let commands = self.leave_name();
        self.say_unsaved_name();
        self.gestures.edit = None;
        commands
    }

    fn end_name(&mut self, end: impl Fn(&mut InlineEdit, Judged) -> Outcome) -> Vec<Command> {
        let Some(edit) = self.gestures.edit.as_mut() else {
            return Vec::new();
        };
        let judged = Self::judged(edit);
        let target = edit.target;
        match end(edit, judged) {
            Outcome::Stay => Vec::new(),
            Outcome::Close => {
                self.gestures.edit = None;
                Vec::new()
            }
            Outcome::Save(name) => self.save_name(target, name),
        }
    }

    /// Saves an acceptable name: at once on this machine, where the field
    /// closes, or by the server, whose answer it waits for.
    fn save_name(&mut self, target: EditTarget, name: String) -> Vec<Command> {
        match target {
            EditTarget::Folder(folder) => {
                self.gestures.edit = None;
                let renamed = FolderName::new(&name)
                    .is_ok_and(|name| self.shelf.library.rename_folder(folder, name));
                renamed.then(|| self.save_library()).into_iter().collect()
            }
            EditTarget::Group(server, channel) => {
                let Ok(parsed) = parse_name(&name) else {
                    return Vec::new();
                };
                let ticket = self.revisions.next();
                if let Some(edit) = self.gestures.edit.as_mut() {
                    edit.sent(ticket, name);
                }
                vec![Command::Request {
                    server,
                    message: ClientMessage::Direct(DirectRequest::RenameConversation {
                        channel_id: channel,
                        name: parsed,
                    }),
                    purpose: Purpose::Rename(target, ticket),
                }]
            }
            EditTarget::Place(server, place) => self.save_place(server, place, name),
        }
    }

    /// Answer to a name sent: the field closes, or shows the refusal; the
    /// refusal of a name no longer in the field is said in the banner.
    pub(super) fn name_answered(
        &mut self,
        (target, ticket): (EditTarget, u64),
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        let error = result.err();
        let refusal = error.as_ref().map(|error| self.name_refusal(target, error));
        let settled = match self.gestures.edit.as_mut() {
            Some(edit) if edit.target == target => {
                let judged = Self::judged(edit);
                edit.answered(ticket, refusal, &judged)
            }
            Some(_) | None => Settled::Elsewhere,
        };
        match (settled, error) {
            (Settled::Close, _) => self.gestures.edit = None,
            (Settled::Elsewhere, Some(error)) => self.name_failed(target, &error),
            (Settled::Stay, _) | (Settled::Elsewhere, None) => {}
        }
        Vec::new()
    }

    /// Why the server refused the name, under the field.
    fn name_refusal(&self, target: EditTarget, error: &RequestError) -> Translated {
        let zone = self.zone;
        match target {
            EditTarget::Group(..) if manager_only(error) => {
                Translated::new(|lang| GroupLabel::ManagerOnly.text(lang).to_owned())
            }
            EditTarget::Folder(_) | EditTarget::Group(..) | EditTarget::Place(..) => {
                Translated::new(|lang| ConnectionText::Request(error.clone(), zone).text(lang))
            }
        }
    }

    /// The same in the banner, the field gone.
    pub(super) fn name_failed(&mut self, target: EditTarget, error: &RequestError) {
        match target {
            EditTarget::Folder(_) => {}
            EditTarget::Group(..) => self.group_failed(error),
            EditTarget::Place(..) => self.place_name_failed(error),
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
        match self.name_row(edit.target, states) {
            Row::Shown => Vec::new(),
            Row::Hidden => self.drop_name(),
            Row::Gone => {
                // Its request answers for itself.
                if !edit.is_sent() {
                    self.say(|_| GestureLabel::NameGone);
                }
                self.gestures.edit = None;
                Vec::new()
            }
        }
    }

    fn name_row(&self, target: EditTarget, states: &dyn ServerStates) -> Row {
        let (exists, shown) = match target {
            EditTarget::Folder(folder) => (
                self.shelf.library.folder(folder).is_some(),
                self.servers_page_in_front(),
            ),
            EditTarget::Group(server, channel) => (
                self.knows_group(server, channel, states),
                self.nothing_over_the_chat()
                    && self.launcher.is_none()
                    && !self.viewer_open()
                    && self.chat_shown(states) == Some((server, channel)),
            ),
            EditTarget::Place(server, place) => (
                self.knows_place(server, place, states),
                self.channels_tab_in_front(server),
            ),
        };
        match (exists, shown) {
            (false, _) => Row::Gone,
            (true, true) => Row::Shown,
            (true, false) => Row::Hidden,
        }
    }

    /// Is this group still mine? One not read again yet after a cut is.
    fn knows_group(&self, server: ServerId, channel: ChannelId, states: &dyn ServerStates) -> bool {
        self.slot(server).is_some()
            && states.state(server).is_none_or(|state| {
                self.awaits_conversations(server) || state.conversations().get(channel).is_some()
            })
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
