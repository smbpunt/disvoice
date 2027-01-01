//! A name changed in place (F568): where it is read, what it may be, who saves
//! it, and what the answer does. The rules are those of [`InlineEdit`]; the
//! names of the administration are in [`super::admin`].

use disvoice_protocol::{ChannelId, ClientMessage, DirectRequest, Nickname, ProfileRequest};

use super::super::super::command::{Command, Purpose};
use super::super::super::focus::{FocusArrival, FocusMove, Form};
use super::super::super::inline_edit::{EditTarget, InlineEdit, Judged, Outcome, Settled};
use super::super::super::intent::{AdminTab, CardTarget, Field};
use super::super::super::library::FolderName;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::admin::roles::refusal as role_refusal;
use super::super::gifs::gif_name;
use super::super::groups::{manager_only, parse_name};
use super::super::nickname::nickname_taken;
use super::super::transfers::sending::request_why;
use crate::i18n::{
    AdminAction, ConnectionText, GifText, GroupLabel, LibraryLabel, Notice, ProfileText,
    ServersLabel, Translated,
};
use crate::servers::{ConnectionStatus, RequestError, ServerId};
use crate::state::rights::ServerRight;

use super::{Row, admin, roles};

impl AppModel {
    /// The pencil: the field opens on the name, its text selected. The one
    /// that was open is left.
    pub(in super::super) fn edit_name(
        &mut self,
        target: EditTarget,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let commands = self.drop_name();
        if let Some(name) = self.name_of(&target, states) {
            self.gestures.on_card = self.card().is_some();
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
    fn name_of(&self, target: &EditTarget, states: &dyn ServerStates) -> Option<String> {
        match *target {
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
            EditTarget::Role(server, role) => self.role_to_rename(server, role, states),
            EditTarget::Gif(server, ref gif) => self.gif_to_change(server, gif),
            EditTarget::Nickname(server, user) => {
                self.nickname_to_change(CardTarget::new(server, user), states)
            }
            EditTarget::ServerName(server) => self.server_to_rename(server, states),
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
            EditTarget::Place(_, place) => admin::judged(place, typed),
            EditTarget::Role(..) => roles::judged(typed),
            EditTarget::Gif(..) => gif_name(typed),
            EditTarget::ServerName(_) => admin::judged_server(typed),
            EditTarget::Nickname(..) => match Nickname::new(typed.trim()) {
                Ok(nickname) => Ok(nickname.to_string()),
                Err(_) => Err(Translated::new(|lang| {
                    ServersLabel::NicknameInvalid.text(lang).to_owned()
                })),
            },
        }
    }

    /// Enter in the field.
    pub(super) fn enter_name(&mut self) -> Vec<Command> {
        self.end_name(InlineEdit::enter)
    }

    /// Press out of the field.
    pub(super) fn leave_name(&mut self) -> Vec<Command> {
        self.end_name(InlineEdit::leave)
    }

    /// The field leaves the screen, whatever is on its way: a refusal then
    /// goes to the banner.
    pub(super) fn drop_name(&mut self) -> Vec<Command> {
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
        let target = edit.target.clone();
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
                let request = DirectRequest::RenameConversation {
                    channel_id: channel,
                    name: parsed,
                };
                self.send_name((server, target), name, ClientMessage::Direct(request))
            }
            EditTarget::Nickname(server, user_id) => {
                let Ok(nickname) = Nickname::new(&name) else {
                    return Vec::new();
                };
                if self.row_waits(server) {
                    return Vec::new();
                }
                let request = ProfileRequest::SetNickname { user_id, nickname };
                self.send_name((server, target), name, ClientMessage::Profile(request))
            }
            EditTarget::Place(server, place) => self.save_place(server, place, name),
            EditTarget::Role(server, role) => self.save_role_name(server, role, name),
            EditTarget::Gif(server, gif) => self.save_gif_name(server, gif, name),
            EditTarget::ServerName(server) => self.save_server_name(server, name),
        }
    }

    /// `name` leaves in `message`; its answer comes back to the field.
    fn send_name(
        &mut self,
        (server, target): (ServerId, EditTarget),
        name: String,
        message: ClientMessage,
    ) -> Vec<Command> {
        let ticket = self.name_leaves(name);
        vec![Command::Request {
            server,
            message,
            purpose: Purpose::Rename(target, ticket),
        }]
    }

    /// The field waits for the answer to `name`, known by this number.
    pub(in super::super) fn name_leaves(&mut self, name: String) -> u64 {
        let ticket = self.revisions.next();
        if let Some(edit) = self.gestures.edit.as_mut() {
            edit.sent(ticket, name);
        }
        ticket
    }

    /// Answer to a name sent: the field closes, or shows the refusal; the
    /// refusal of a name no longer in the field is said in the banner.
    pub(in super::super) fn name_answered(
        &mut self,
        (target, ticket): (EditTarget, u64),
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        let error = result.err();
        let refusal = error
            .as_ref()
            .map(|error| self.name_refusal(&target, error));
        let settled = match self.gestures.edit.as_mut() {
            Some(edit) if edit.target == target => {
                let judged = Self::judged(edit);
                edit.answered(ticket, refusal, &judged)
            }
            Some(_) | None => Settled::Elsewhere,
        };
        match (settled, &error) {
            (Settled::Close, _) => self.gestures.edit = None,
            (Settled::Elsewhere, Some(error)) => self.name_failed(&target, error),
            (Settled::Stay, _) | (Settled::Elsewhere, None) => {}
        }
        match target {
            EditTarget::Nickname(server, user) if error.is_none() => {
                self.members_renamed(server);
                self.card_renamed(CardTarget::new(server, user))
            }
            EditTarget::Gif(server, gif) => {
                self.gif_name_answered(server, &gif, ticket, error.as_ref())
            }
            EditTarget::Folder(_)
            | EditTarget::Group(..)
            | EditTarget::Place(..)
            | EditTarget::Role(..)
            | EditTarget::Nickname(..)
            | EditTarget::ServerName(_) => Vec::new(),
        }
    }

    /// Why the server refused the name, under the field.
    fn name_refusal(&self, target: &EditTarget, error: &RequestError) -> Translated {
        let zone = self.zone;
        match target {
            EditTarget::Group(..) if manager_only(error) => {
                Translated::new(|lang| GroupLabel::ManagerOnly.text(lang).to_owned())
            }
            EditTarget::Nickname(..) if nickname_taken(error) => {
                Translated::new(|lang| ProfileText::NicknameTaken.text(lang))
            }
            EditTarget::Role(..) => role_refusal(AdminAction::RenameRole, error, zone),
            EditTarget::Gif(..) => {
                let refused = GifText::RenameFailed(request_why(error));
                Translated::new(|lang| refused.text(lang))
            }
            EditTarget::Folder(_)
            | EditTarget::Group(..)
            | EditTarget::Place(..)
            | EditTarget::Nickname(..)
            | EditTarget::ServerName(_) => {
                Translated::new(|lang| ConnectionText::Request(error.clone(), zone).text(lang))
            }
        }
    }

    /// The same in the banner, the field gone.
    pub(in super::super) fn name_failed(&mut self, target: &EditTarget, error: &RequestError) {
        match target {
            EditTarget::Folder(_) => {}
            EditTarget::Group(..) => self.group_failed(error),
            EditTarget::Place(..) => self.place_name_failed(error),
            EditTarget::Role(..) => self.role_name_failed(error),
            EditTarget::Gif(..) => {
                let refused = GifText::RenameFailed(request_why(error));
                self.tell(Notice::new(|_| &refused));
            }
            EditTarget::Nickname(..) => self.nickname_failed(error),
            EditTarget::ServerName(_) => self.server_name_failed(error),
        }
    }

    pub(super) fn name_row(&self, target: &EditTarget, states: &dyn ServerStates) -> Row {
        let (exists, shown) = match *target {
            EditTarget::Folder(folder) => (
                self.shelf.library.folder(folder).is_some(),
                self.servers_page_in_front(),
            ),
            // The manager no longer sees the members (F603).
            EditTarget::Group(server, _)
                if states
                    .state(server)
                    .is_some_and(|state| !state.may(ServerRight::SeeMembers)) =>
            {
                return Row::Refused;
            }
            EditTarget::Group(server, channel) => (
                self.knows_group(server, channel, states),
                self.nothing_over_the_chat()
                    && self.launcher.is_none()
                    && !self.viewer_open()
                    && self.chat_shown(states) == Some((server, channel)),
            ),
            EditTarget::Place(server, place) => self.place_row(server, place, states),
            EditTarget::Role(server, role) => self.role_row(server, role, states),
            EditTarget::ServerName(server) => (
                self.slot(server).is_some(),
                self.admin_tab_in_front(server, AdminTab::Server),
            ),
            // Nothing says that a GIF left the library but an answer, which
            // closes the field.
            EditTarget::Gif(server, ref gif) => {
                (self.slot(server).is_some(), self.gif_in_front(server, gif))
            }
            // The card or the tab left, the name is kept (F587); a window that
            // comes over the card takes nothing, and its server stopped has no
            // one left to rename.
            EditTarget::Nickname(server, user) => {
                let stopped = self
                    .slot(server)
                    .is_none_or(|slot| matches!(slot.status, ConnectionStatus::Stopped(_)));
                return match self.nickname_row(CardTarget::new(server, user), states) {
                    _ if stopped => Row::Gone,
                    row => row,
                };
            }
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
}
