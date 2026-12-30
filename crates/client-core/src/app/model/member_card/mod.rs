//! Card of a member (F306 to F311), model side: one card at a time, a
//! panel near the click; its profile is asked by `fetch_profile` at the
//! opening and again on `profile_changed`, while the nickname, the role
//! and the picture follow their own events and the status is read live
//! from the state (F311). It stays open when the member goes offline
//! (F309). What it offers is decided by [`rights::card_actions`]; the
//! actions are in `actions`, the following of the member in `live`.

mod actions;
mod live;
pub(crate) mod rights;

use disvoice_protocol::{AvatarId, Profile, ProfileLink, UserId};

use super::super::command::Command;
use super::super::field_text::{Changes, FieldText};
use super::super::focus::Form;
use super::super::intent::{
    BanChoice, CardAnchor, CardTarget, DirectIntent, Field, Intent, MemberCardIntent, Slider,
};
use super::super::panels::Panel;
use super::super::states::ServerStates;
use super::{AppModel, Screen};
use crate::i18n::{CardRemoval, Translated};
use crate::servers::ServerId;
use actions::CardRequest;
use live::fetch;
use rights::CardAction;

/// The open card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MemberCard {
    /// Server of the member, where the click was (F308).
    pub(crate) server: ServerId,
    /// The member.
    pub(crate) user: UserId,
    /// Click that opened it, which places it (F306).
    pub(crate) anchor: CardAnchor,
    /// Profile read by `fetch_profile`.
    pub(crate) profile: Fetched,
    /// Step in progress inside the card.
    pub(crate) step: CardStep,
    /// Ticket of the last `fetch_profile`: an older answer is ignored.
    ticket: u64,
    /// The profile was read in the server's current session, or before
    /// its last `welcome`.
    pub(crate) read: ReadIn,
}

/// Session in which the profile of the card was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReadIn {
    /// The current one.
    Current,
    /// An earlier one: read again since the `welcome`.
    Former,
}

/// Profile of the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fetched {
    /// Asked, not yet received.
    Waiting,
    /// Received; kept while it is asked again.
    Shown(Box<Profile>),
    /// Refused or lost before a first answer.
    Failed(Translated),
}

impl Fetched {
    /// The profile received, if any.
    pub(crate) fn profile(&self) -> Option<&Profile> {
        match self {
            Self::Shown(profile) => Some(profile),
            Self::Waiting | Self::Failed(_) => None,
        }
    }
}

/// Step in progress inside the card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CardStep {
    /// Nothing.
    Idle,
    /// Warning before opening this link (F295).
    Link(ProfileLink),
    /// Nickname given by an admin, being typed (F283).
    Rename(FieldText),
    /// Kick to confirm.
    Kick,
    /// Ban duration to choose.
    Ban,
    /// Ban for this duration, to confirm.
    ConfirmBan(BanChoice),
    /// « Retirer la photo ? » (F302, F377).
    RemoveAvatar,
}

/// What a request of the card is for: its `ack` reads the profile again,
/// its refusal is said in the banner.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CardPurpose {
    /// Nickname given by an admin (F283): the input stays on a refusal.
    Rename,
    /// Role given.
    Role,
    /// Removal from the profile (F296, F302).
    Removal(CardRemoval),
}

impl MemberCard {
    /// Its own actions, on its member only: moderation, volume, blocking
    /// (F335), the card's buttons and its nickname input.
    pub(crate) fn accepts(&self, intent: &Intent) -> bool {
        match intent {
            Intent::Moderate(action) => action.target() == self.user,
            Intent::Slide(Slider::UserVolume(user), _) => *user == self.user,
            Intent::Direct(
                DirectIntent::Block(server, user) | DirectIntent::Unblock(server, user),
            ) => (*server, *user) == (self.server, self.user),
            other => matches!(
                other,
                Intent::MemberCard(_)
                    | Intent::Edit(Field::MemberNickname, _)
                    | Intent::Submit(Field::MemberNickname)
            ),
        }
    }

    /// The picture of the profile read, once read in the current session:
    /// after a reconnection, a member the online list does not confirm
    /// shows their picture only once their profile is read again (F311).
    pub(crate) fn read_avatar(&self) -> Option<&AvatarId> {
        match self.read {
            ReadIn::Current => self.profile.profile()?.avatar.as_ref(),
            ReadIn::Former => None,
        }
    }

    /// Escape: the step in progress goes back; `false` if there was none.
    pub(crate) fn cancel(&mut self) -> bool {
        let stepped = self.step != CardStep::Idle;
        self.step = CardStep::Idle;
        stepped
    }

    /// A nickname typed and modified: a click outside, a link or another
    /// card does not throw it away (F306).
    pub(crate) fn changes(&self) -> Changes {
        match &self.step {
            CardStep::Rename(field) => field.changes(),
            CardStep::Idle
            | CardStep::Link(_)
            | CardStep::Kick
            | CardStep::Ban
            | CardStep::ConfirmBan(_)
            | CardStep::RemoveAvatar => Changes::Untouched,
        }
    }

    /// Is a modified nickname being typed?
    pub(crate) fn typing(&self) -> bool {
        self.changes() == Changes::Modified
    }

    /// Form of the card, as the keyboard walks through it: the nickname
    /// input, while it is shown.
    pub(crate) fn form(&self) -> Option<Form> {
        match &self.step {
            CardStep::Rename(_) => Some(Form::MemberNickname),
            CardStep::Idle
            | CardStep::Link(_)
            | CardStep::Kick
            | CardStep::Ban
            | CardStep::ConfirmBan(_)
            | CardStep::RemoveAvatar => None,
        }
    }

    /// Nickname input of the card, while it is shown.
    pub(crate) fn nickname_mut(&mut self) -> Option<&mut FieldText> {
        match &mut self.step {
            CardStep::Rename(field) => Some(field),
            CardStep::Idle
            | CardStep::Link(_)
            | CardStep::Kick
            | CardStep::Ban
            | CardStep::ConfirmBan(_)
            | CardStep::RemoveAvatar => None,
        }
    }
}

impl AppModel {
    /// Actions of the card.
    pub(super) fn member_card_intent(
        &mut self,
        action: MemberCardIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            MemberCardIntent::Open(target, anchor) => self.open_card(target, anchor, states),
            MemberCardIntent::Close => {
                self.close_card();
                Vec::new()
            }
            MemberCardIntent::AskLink(link) => {
                self.ask_link(link);
                Vec::new()
            }
            MemberCardIntent::LinkOpened | MemberCardIntent::Back => {
                if let Some(card) = self.card_mut() {
                    card.cancel();
                }
                Vec::new()
            }
            MemberCardIntent::EditMine => self.edit_mine(states),
            MemberCardIntent::SendDirect => self.send_direct(states),
            MemberCardIntent::StartRename => {
                self.start_rename(states);
                Vec::new()
            }
            MemberCardIntent::ConfirmRename => self.confirm_rename(states),
            MemberCardIntent::Kick => self.ask_step(CardStep::Kick, CardAction::Kick, states),
            MemberCardIntent::StartBan => self.ask_step(CardStep::Ban, CardAction::Ban, states),
            MemberCardIntent::Ban(choice) => {
                self.ask_step(CardStep::ConfirmBan(choice), CardAction::Ban, states)
            }
            MemberCardIntent::ConfirmKick => self.card_request(CardRequest::Kick, states),
            MemberCardIntent::ConfirmBan => self.card_request(CardRequest::Ban, states),
            MemberCardIntent::SetRole(role) => self.card_request(CardRequest::Role(role), states),
            MemberCardIntent::ClearTagline => self.card_request(CardRequest::Tagline, states),
            MemberCardIntent::RemoveLink(link) => {
                self.card_request(CardRequest::Link(link), states)
            }
            MemberCardIntent::RemoveAvatar => {
                self.ask_step(CardStep::RemoveAvatar, CardAction::RemoveAvatar, states)
            }
            MemberCardIntent::ConfirmRemoveAvatar => self.card_request(CardRequest::Avatar, states),
        }
    }

    /// A step that asks before acting: nothing is sent yet.
    fn ask_step(
        &mut self,
        step: CardStep,
        action: CardAction,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.enter_step(step, action, states);
        Vec::new()
    }

    /// Nickname typed in the card (F283).
    pub(super) fn edit_card_nickname(&mut self, text: String) {
        if let Some(field) = self.card_mut().and_then(MemberCard::nickname_mut) {
            field.edited(text);
        }
    }

    /// The open card, if there is one, alone or over the administration page
    /// (F587).
    pub(crate) fn card(&self) -> Option<&MemberCard> {
        match &self.panel {
            Some(Panel::MemberCard(card)) => Some(card),
            Some(Panel::Admin(admin)) => admin.card.as_deref(),
            Some(Panel::Settings(_) | Panel::Token(_) | Panel::Music(_) | Panel::Group(_))
            | None => None,
        }
    }

    pub(super) fn card_mut(&mut self) -> Option<&mut MemberCard> {
        match &mut self.panel {
            Some(Panel::MemberCard(card)) => Some(card),
            Some(Panel::Admin(admin)) => admin.card.as_deref_mut(),
            Some(Panel::Settings(_) | Panel::Token(_) | Panel::Music(_) | Panel::Group(_))
            | None => None,
        }
    }

    /// Closes the card; the page it is over stays.
    pub(super) fn close_card(&mut self) {
        match self.panel.as_mut() {
            Some(Panel::Admin(admin)) => admin.card = None,
            Some(_) | None => self.close_panel(),
        }
    }

    /// Opens the card of a member, near the click, in place of the open
    /// one, and asks for their profile (F306, F308, F309): the member
    /// online or not, the server knows them. Their server must be on
    /// screen, alone or through the home, and its link up (connected and
    /// synchronized): stopped or reconnecting, nothing opens. A nickname
    /// being typed on the open card keeps it. The "who reacted" tooltip
    /// the click may come from closes: the card covers the pointer.
    fn open_card(
        &mut self,
        target: CardTarget,
        anchor: CardAnchor,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.card().is_some_and(MemberCard::typing) {
            return Vec::new();
        }
        let CardTarget { server, user } = target;
        let shown = match self.screen {
            Screen::Server(displayed) => displayed == server,
            Screen::Home => true,
            Screen::Servers => false,
        };
        if !shown || !self.connected(states).contains(&server) {
            return Vec::new();
        }
        self.reacting.hide_tip();
        let ticket = self.revisions.next();
        let card = Box::new(MemberCard {
            server,
            user,
            anchor,
            profile: Fetched::Waiting,
            step: CardStep::Idle,
            ticket,
            read: ReadIn::Current,
        });
        match self.panel.as_mut() {
            Some(Panel::Admin(admin)) if admin.server == server => admin.card = Some(card),
            Some(_) | None => self.panel = Some(Panel::MemberCard(card)),
        }
        vec![fetch(server, user, ticket)]
    }
}
