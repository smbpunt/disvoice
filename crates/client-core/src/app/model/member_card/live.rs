//! The open card follows its member (F311): its profile is asked again on
//! `profile_changed`, on `profile_features_changed`, after a
//! synchronization and after the `ack` of a request of the card; the
//! nickname, the roles and the picture follow their own events. A step
//! whose action is no longer offered goes away.

use disvoice_protocol::{
    ClientMessage, ErrorCode, ProfileEvent, ProfileRequest, RoleEvent, ServerMessage, UserId,
};

use super::super::super::command::{Asked, Command};
use super::super::super::intent::CardTarget;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::rights::{CardAction, card_actions};
use super::{CardPurpose, CardStep, Fetched, MemberCard, ReadIn};
use crate::i18n::{ConnectionText, MemberCardText, Translated};
use crate::servers::{ConnectionStatus, RequestError, ServerEvent, ServerEventKind, ServerId};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

impl AppModel {
    /// Asks the profile of the open card again (F311).
    pub(super) fn refetch_card(&mut self) -> Vec<Command> {
        let ticket = self.revisions.next();
        let Some(card) = self.card_mut() else {
            return Vec::new();
        };
        card.ticket = ticket;
        vec![fetch(card.server, card.user, ticket)]
    }

    /// Answer of a `fetch_profile`: only the last one asked by the open
    /// card counts. A failure after a first answer keeps the profile shown.
    pub(crate) fn card_answered(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: Result<ServerMessage, RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let zone = self.zone;
        let state = states.state(server);
        let visitor = state.is_some_and(is_visitor);
        // After a reconnection, my conversations come a little later.
        let met = self.awaits_conversations(server)
            || self
                .card()
                .is_some_and(|card| state.is_some_and(|state| state.meets(card.user)));
        let Some(card) = self.card_mut() else {
            return Vec::new();
        };
        if card.server != server || card.ticket != ticket {
            return Vec::new();
        }
        match result {
            Ok(ServerMessage::Profile(ProfileEvent::Profile { profile, .. }))
                if profile.user_id == card.user =>
            {
                card.profile = Fetched::Shown(Box::new(profile));
                card.read = ReadIn::Current;
            }
            Ok(other) => tracing::debug!("profile expected, got {other:?}"),
            // Someone met in a voice channel or in a conversation keeps a card
            // (F602, F603), the mere author of a message has none (X207).
            Err(RequestError::Rejected(ErrorCode::NotFound)) if visitor => {
                card.profile = Fetched::Withheld;
                if !met {
                    self.close_card();
                }
            }
            Err(error) => {
                if card.profile == Fetched::Waiting {
                    card.profile = Fetched::Failed(Translated::new(move |lang| {
                        let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                        MemberCardText::Unavailable(reason).text(lang)
                    }));
                }
            }
        }
        Vec::new()
    }

    /// `ack` of a request of the card: the profile is read again, no event being
    /// sure to come for a member offline or Invisible (F311).
    pub(crate) fn card_acked(&mut self, server: ServerId) -> Vec<Command> {
        if self.card().is_none_or(|card| card.server != server) {
            return Vec::new();
        }
        self.refetch_card()
    }

    /// The nickname of `member` changed: their open card is read again, as
    /// after its other requests.
    pub(in super::super) fn card_renamed(&mut self, member: CardTarget) -> Vec<Command> {
        if self.card_is_of(member) {
            self.refetch_card()
        } else {
            Vec::new()
        }
    }

    /// A request of the card refused: said in the banner.
    pub(crate) fn card_failed(&mut self, why: CardPurpose, error: &RequestError) {
        match why {
            CardPurpose::Removal(removal) => {
                let (zone, error) = (self.zone, error.clone());
                self.say(move |lang| {
                    let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                    MemberCardText::Failed { removal, reason }
                });
            }
        }
    }

    /// Server event, after the state (F311): the open card follows its
    /// member; it closes when its server stops.
    pub(crate) fn card_event(
        &mut self,
        event: &ServerEvent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(card) = self.card_mut().filter(|card| card.server == event.server) else {
            return Vec::new();
        };
        let user = card.user;
        let commands = match &event.kind {
            ServerEventKind::Status(ConnectionStatus::Stopped(_)) => {
                self.close_card();
                return Vec::new();
            }
            ServerEventKind::Synchronized => {
                card.read = ReadIn::Former;
                self.refetch_card()
            }
            ServerEventKind::Message(message) => match follow(card, user, message) {
                Follow::Refetch => self.refetch_card(),
                // Gone from the voice where a visitor met them, or an admin
                // offline: the server tells which.
                Follow::Left if states.state(event.server).is_some_and(is_visitor) => {
                    self.refetch_card()
                }
                Follow::Left => Vec::new(),
                Follow::Done => Vec::new(),
            },
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => Vec::new(),
        };
        self.drop_stale_step(states);
        commands
    }

    /// A step whose action the card no longer offers goes away: a ban to
    /// confirm once I am no longer an admin, for example.
    pub(super) fn drop_stale_step(&mut self, states: &dyn ServerStates) {
        let Some(card) = self.card() else {
            return;
        };
        let Some(state) = states.state(card.server) else {
            return;
        };
        let offered = card_actions(card, state);
        let stale = step_action(&card.step).is_some_and(|action| !offered.contains(&action));
        if stale && let Some(card) = self.card_mut() {
            card.step = CardStep::Idle;
        }
    }
}

/// Action a step leads to, if it needs one.
fn step_action(step: &CardStep) -> Option<CardAction> {
    match step {
        CardStep::Idle | CardStep::Link(_) => None,
        CardStep::Ban | CardStep::ConfirmBan(_) => Some(CardAction::Ban),
    }
}

/// What a message asks of the open card.
enum Follow {
    /// They are no longer online, nor in voice, for me.
    Left,
    /// Nothing more (applied, or not about it).
    Done,
    /// Its profile is to be asked again.
    Refetch,
}

/// Applies to the card what a message changes of its member.
fn follow(card: &mut MemberCard, user: UserId, message: &ServerMessage) -> Follow {
    let shown = match &mut card.profile {
        Fetched::Shown(profile) => Some(profile),
        Fetched::Waiting | Fetched::Failed(_) | Fetched::Withheld => None,
    };
    if let ServerMessage::Roles(RoleEvent::MemberRolesChanged { members }) = message {
        let member = members.as_slice().iter().find(|told| told.user_id == user);
        if let Some((profile, member)) = shown.zip(member) {
            profile.standing = member.standing.clone();
        }
        return Follow::Done;
    }
    let event = match message {
        ServerMessage::Profile(event) => event,
        // What the server tells me of them may have changed (F607).
        ServerMessage::ViewRefreshed { .. } => return Follow::Refetch,
        ServerMessage::UserDisconnected { user_id } if *user_id == user => return Follow::Left,
        _ => return Follow::Done,
    };
    match event {
        ProfileEvent::NicknameChanged { user_id, nickname } => {
            if let Some(profile) = shown.filter(|_| *user_id == user) {
                profile.nickname.clone_from(nickname);
            }
            Follow::Done
        }
        ProfileEvent::AvatarChanged { user_id, avatar } => {
            if let Some(profile) = shown.filter(|_| *user_id == user) {
                profile.avatar.clone_from(avatar);
            }
            Follow::Done
        }
        ProfileEvent::ProfileChanged { user_id } if *user_id == user => Follow::Refetch,
        // A part switched on or off reads differently (F312).
        ProfileEvent::ProfileFeaturesChanged { .. } => Follow::Refetch,
        // The status is read live from the state.
        ProfileEvent::ProfileChanged { .. }
        | ProfileEvent::StatusChanged { .. }
        | ProfileEvent::ProfileModerated { .. }
        | ProfileEvent::Profile { .. }
        | ProfileEvent::MemberCountChanged { .. } => Follow::Done,
    }
}

/// Do I not see the members of this server (F602)?
fn is_visitor(state: &ServerState) -> bool {
    !state.may(ServerRight::SeeMembers)
}

/// `fetch_profile` of `user`, answered to the card by `ticket`.
pub(super) fn fetch(server: ServerId, user: UserId, ticket: u64) -> Command {
    Command::Ask {
        server,
        message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id: user }),
        asked: Asked::Profile(ticket),
    }
}
