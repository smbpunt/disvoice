//! A name changed in place by its pencil (F568): one field open in the
//! whole application, on a target named by its identifier. What Enter, a
//! press elsewhere and the answer of the server do is decided here, without
//! network nor screen; who judges and who saves the name is the model's.

use disvoice_protocol::{
    ChannelId, GifId, MAX_NAME_CHARS, MAX_NICKNAME_CHARS, MAX_ROLE_NAME_CHARS, RoleId, UserId,
};

use super::field_text::{FieldText, Revisions};
use super::intent::AdminTarget;
use super::library::{FolderId, MAX_FOLDER_NAME_CHARS};
use crate::i18n::Translated;
use crate::servers::ServerId;

/// Whose name a pencil changes. Every place with a pencil has its variant
/// here.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditTarget {
    /// A folder of "Your servers" (F176).
    Folder(FolderId),
    /// A group of direct messages, for its manager (F379).
    Group(ServerId, ChannelId),
    /// A category or a channel, for the admins (F573, F574).
    Place(ServerId, AdminTarget),
    /// A role, built-in ones included, for the admins (F592, F593).
    Role(ServerId, RoleId),
    /// A GIF of the library, for the admins (F588).
    Gif(ServerId, GifId),
    /// The nickname of a member, for an admin, on their card (F283).
    Nickname(ServerId, UserId),
    /// The name of a server, for the admins, in its "Server" tab (F573).
    ServerName(ServerId),
}

impl EditTarget {
    /// Characters its name may have: no more can be typed.
    pub(crate) fn max_chars(&self) -> usize {
        match self {
            Self::Folder(_) => MAX_FOLDER_NAME_CHARS,
            Self::Group(..) | Self::Place(..) | Self::Gif(..) | Self::ServerName(_) => {
                MAX_NAME_CHARS
            }
            Self::Role(..) => MAX_ROLE_NAME_CHARS,
            Self::Nickname(..) => MAX_NICKNAME_CHARS,
        }
    }
}

#[cfg(feature = "test-support")]
impl EditTarget {
    /// The name of a group, for the tests of the interface, which name no
    /// server.
    pub fn for_interface_tests(channel: ChannelId) -> Self {
        Self::Group(ServerId(0), channel)
    }
}

/// Where the name being changed stands.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    /// Being typed.
    Typing,
    /// Sent to the server, whose answer is awaited.
    Sent { ticket: u64, name: String },
    /// Refused, by the client or by the server, and why.
    Refused(Translated),
}

/// The name as it would be saved, or why it cannot be.
pub(crate) type Judged = Result<String, Translated>;

/// What becomes of the field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// It stays open.
    Stay,
    /// It closes, nothing is saved.
    Close,
    /// This name is to be saved.
    Save(String),
}

/// What the answer of the server does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Settled {
    /// The name is accepted: the field closes.
    Close,
    /// The field stays: the refusal is under it, or something else was typed
    /// after an accepted name.
    Stay,
    /// The answer is about a name this field no longer shows: a refusal is
    /// for the banner.
    Elsewhere,
}

/// The open field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InlineEdit {
    pub(crate) target: EditTarget,
    pub(crate) text: FieldText,
    /// The name when the field opened, or the last one accepted since: the
    /// same one sends nothing.
    base: String,
    stage: Stage,
    /// Names sent before the last one, still unanswered.
    earlier: Vec<(u64, String)>,
    /// Left by a press elsewhere: the keyboard is no longer for it.
    left: bool,
}

impl InlineEdit {
    pub(crate) fn open(target: EditTarget, name: &str, revisions: &mut Revisions) -> Self {
        Self {
            target,
            text: FieldText::written(name, revisions),
            base: name.to_owned(),
            stage: Stage::Typing,
            earlier: Vec::new(),
            left: false,
        }
    }

    /// The user typed: a refusal no longer speaks of what is typed.
    pub(crate) fn typed(&mut self, text: String) {
        self.text.edited(text);
        self.left = false;
        if matches!(self.stage, Stage::Refused(_)) {
            self.stage = Stage::Typing;
        }
    }

    /// Enter: a refused name keeps the field open.
    pub(crate) fn enter(&mut self, judged: Judged) -> Outcome {
        self.left = false;
        match judged {
            Ok(name) => self.keep(name),
            Err(why) => {
                self.stage = Stage::Refused(why);
                Outcome::Stay
            }
        }
    }

    /// A press elsewhere: an invalid or refused name is given up.
    pub(crate) fn leave(&mut self, judged: Judged) -> Outcome {
        self.left = true;
        match (judged, &self.stage) {
            (Err(_), _) | (Ok(_), Stage::Refused(_)) => Outcome::Close,
            (Ok(name), Stage::Typing | Stage::Sent { .. }) => self.keep(name),
        }
    }

    /// An acceptable name: nothing to do if it is already saved, or on its
    /// way.
    fn keep(&self, name: String) -> Outcome {
        match &self.stage {
            Stage::Sent { name: sent, .. } if *sent == name => Outcome::Stay,
            Stage::Typing | Stage::Refused(_) if name == self.base => Outcome::Close,
            Stage::Sent { .. } | Stage::Typing | Stage::Refused(_) => Outcome::Save(name),
        }
    }

    /// `name` goes to the server, its answer named by `ticket`.
    pub(crate) fn sent(&mut self, ticket: u64, name: String) {
        let last = std::mem::replace(&mut self.stage, Stage::Sent { ticket, name });
        if let Stage::Sent { ticket, name } = last {
            self.earlier.push((ticket, name));
        }
    }

    /// The server answered the request `ticket`; `judged` is what is typed
    /// now.
    pub(crate) fn answered(
        &mut self,
        ticket: u64,
        refusal: Option<Translated>,
        judged: &Judged,
    ) -> Settled {
        if let Some(at) = self.earlier.iter().position(|(sent, _)| *sent == ticket) {
            let (_, name) = self.earlier.remove(at);
            if refusal.is_some() {
                return Settled::Elsewhere;
            }
            // The server has it, until it answers the next one.
            self.base = name;
            return Settled::Stay;
        }
        let Stage::Sent { ticket: sent, name } = &self.stage else {
            return Settled::Elsewhere;
        };
        if *sent != ticket {
            return Settled::Elsewhere;
        }
        let same = judged.as_ref() == Ok(name);
        match refusal {
            Some(why) if same => {
                self.stage = Stage::Refused(why);
                Settled::Stay
            }
            Some(_) => {
                self.stage = Stage::Typing;
                Settled::Elsewhere
            }
            None if same => Settled::Close,
            None => {
                self.base = name.clone();
                self.stage = Stage::Typing;
                Settled::Stay
            }
        }
    }

    /// Why the name is refused, under the field.
    pub(crate) fn refusal(&self) -> Option<&Translated> {
        match &self.stage {
            Stage::Refused(why) => Some(why),
            Stage::Typing | Stage::Sent { .. } => None,
        }
    }

    /// Is its name on its way to the server?
    pub(crate) fn is_sent(&self) -> bool {
        matches!(self.stage, Stage::Sent { .. })
    }

    /// Does the field still ask for the keyboard?
    pub(crate) fn has_keyboard(&self) -> bool {
        !self.left
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit() -> InlineEdit {
        let target = EditTarget::Group(ServerId(1), ChannelId::new(50).unwrap());
        InlineEdit::open(target, "Jeux", &mut Revisions::default())
    }

    fn valid(name: &str) -> Judged {
        Ok(name.to_owned())
    }

    fn invalid() -> Judged {
        Err("invalid".into())
    }

    /// F568: an unchanged name sends nothing, by Enter or a press elsewhere.
    #[test]
    fn an_unchanged_name_sends_nothing() {
        assert_eq!(edit().enter(valid("Jeux")), Outcome::Close);
        assert_eq!(edit().leave(valid("Jeux")), Outcome::Close);
        assert_eq!(edit().enter(valid("Raid")), Outcome::Save("Raid".into()));
        assert_eq!(edit().leave(valid("Raid")), Outcome::Save("Raid".into()));
    }

    /// F568: invalid at Enter, the field stays with the reason; a press
    /// elsewhere gives it up. Typing again takes the reason away.
    #[test]
    fn an_invalid_name_stays_at_enter_and_goes_elsewhere() {
        let mut edit = edit();
        assert_eq!(edit.enter(invalid()), Outcome::Stay);
        assert!(edit.refusal().is_some());
        assert_eq!(edit.clone().leave(valid("Raid")), Outcome::Close);
        edit.typed("Raid".into());
        assert_eq!(edit.refusal(), None);
        assert_eq!(edit.leave(valid("Raid")), Outcome::Save("Raid".into()));
        assert_eq!(self::edit().leave(invalid()), Outcome::Close);
    }

    /// The field waits for the answer; the same name does not leave twice.
    #[test]
    fn the_field_waits_for_the_answer() {
        let mut edit = edit();
        edit.typed("Raid".into());
        edit.sent(7, "Raid".into());
        assert_eq!(edit.enter(valid("Raid")), Outcome::Stay);
        assert_eq!(edit.leave(valid("Raid")), Outcome::Stay);
        assert_eq!(edit.answered(6, None, &valid("Raid")), Settled::Elsewhere);
        assert_eq!(edit.answered(7, None, &valid("Raid")), Settled::Close);
    }

    /// F568: refused by the server, the reason is under the field, and a
    /// press elsewhere gives the name up.
    #[test]
    fn a_refusal_of_the_server_keeps_the_field() {
        let mut edit = edit();
        edit.sent(7, "Raid".into());
        let settled = edit.answered(7, Some("taken".into()), &valid("Raid"));
        assert_eq!(settled, Settled::Stay);
        assert_eq!(edit.refusal(), Some(&"taken".into()));
        assert_eq!(edit.leave(valid("Raid")), Outcome::Close);
    }

    /// What is typed while the answer is on its way stays: an accepted name
    /// becomes the one to compare with, a refusal goes to the banner.
    #[test]
    fn typing_during_the_answer_is_kept() {
        let mut accepted = edit();
        accepted.sent(7, "Raid".into());
        accepted.typed("Raids".into());
        let mut refused = accepted.clone();
        assert_eq!(accepted.answered(7, None, &valid("Raids")), Settled::Stay);
        assert_eq!(accepted.enter(valid("Raid")), Outcome::Close);
        assert_eq!(accepted.enter(valid("Jeux")), Outcome::Save("Jeux".into()));
        let settled = refused.answered(7, Some("taken".into()), &valid("Raids"));
        assert_eq!(settled, Settled::Elsewhere);
        assert_eq!(refused.refusal(), None);
        assert_eq!(refused.enter(valid("Jeux")), Outcome::Close);
    }

    /// Back to the first name while another one is on its way: it leaves
    /// too.
    #[test]
    fn the_first_name_can_leave_after_another_one() {
        let mut edit = edit();
        edit.sent(7, "Raid".into());
        edit.typed("Jeux".into());
        assert_eq!(edit.enter(valid("Jeux")), Outcome::Save("Jeux".into()));
    }

    /// The keyboard goes elsewhere with the press, and comes back by typing.
    #[test]
    fn a_press_elsewhere_gives_the_keyboard_back() {
        let mut edit = edit();
        edit.sent(7, "Raid".into());
        assert!(edit.has_keyboard());
        edit.leave(valid("Raid"));
        assert!(!edit.has_keyboard());
        edit.typed("Raids".into());
        assert!(edit.has_keyboard());
    }
    /// A name replaced before its answer, then accepted, is the one the server
    /// has: going back to the first one is a change.
    #[test]
    fn an_accepted_name_already_replaced_is_the_base() {
        let mut edit = edit();
        edit.sent(7, "Raid".into());
        edit.sent(8, "Jeux".into());
        assert_eq!(edit.answered(7, None, &valid("Jeux")), Settled::Stay);
        assert!(edit.is_sent());
        let refused = Some(Translated::new(|_| "no".into()));
        assert_eq!(edit.answered(8, refused, &valid("Jeux")), Settled::Stay);
        assert_eq!(edit.enter(valid("Jeux")), Outcome::Save("Jeux".into()));
    }
}
