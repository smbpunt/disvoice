//! The open card follows its member (F311): its profile is asked again on
//! `profile_changed`, on `profile_features_changed`, after a
//! synchronization and after the `ack` of a request of the card; the
//! nickname, the role and the picture follow their own events. A step
//! whose action is no longer offered goes away.

use disvoice_protocol::{ClientMessage, ProfileEvent, ProfileRequest, ServerMessage, UserId};

use super::super::super::command::{Asked, Command};
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::rights::{CardAction, card_actions};
use super::{CardPurpose, CardStep, Fetched, MemberCard, ReadIn};
use crate::i18n::{AdminAction, ConnectionText, MemberCardText, Translated};
use crate::servers::{ConnectionStatus, RequestError, ServerEvent, ServerEventKind, ServerId};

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
    ) -> Vec<Command> {
        let zone = self.zone;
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

    /// `ack` of a request of the card: the nickname input closes, and the
    /// profile is read again, no event being sure to come for a member
    /// offline or Invisible (F311).
    pub(crate) fn card_acked(&mut self, server: ServerId, why: CardPurpose) -> Vec<Command> {
        let Some(card) = self.card_mut().filter(|card| card.server == server) else {
            return Vec::new();
        };
        if why == CardPurpose::Rename && matches!(card.step, CardStep::Rename(_)) {
            card.step = CardStep::Idle;
        }
        self.refetch_card()
    }

    /// A request of the card refused: said in the banner; a refused
    /// nickname stays in its input, to be corrected.
    pub(crate) fn card_failed(&mut self, server: ServerId, why: CardPurpose, error: &RequestError) {
        match why {
            CardPurpose::Rename => self.nickname_failed(error),
            CardPurpose::Role => self.admin_failed(server, AdminAction::SetRole, error),
            CardPurpose::Removal(removal) => {
                let (zone, error) = (self.zone, error.clone());
                self.notice = Some(Translated::new(move |lang| {
                    let reason = ConnectionText::Request(error.clone(), zone).text(lang);
                    MemberCardText::Failed { removal, reason }.text(lang)
                }));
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
                self.close_panel();
                return Vec::new();
            }
            ServerEventKind::Synchronized => {
                card.read = ReadIn::Former;
                self.refetch_card()
            }
            ServerEventKind::Message(message) => match follow(card, user, message) {
                Follow::Refetch => self.refetch_card(),
                Follow::Done => Vec::new(),
            },
            ServerEventKind::Status(_) | ServerEventKind::Voice(_) => Vec::new(),
        };
        self.drop_stale_step(states);
        commands
    }

    /// A step whose action the card no longer offers goes away: a kick
    /// to confirm for a member no longer seen connected, for example.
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
        CardStep::Rename(_) => Some(CardAction::Rename),
        CardStep::Kick => Some(CardAction::Kick),
        CardStep::Ban | CardStep::ConfirmBan(_) => Some(CardAction::Ban),
        CardStep::RemoveAvatar => Some(CardAction::RemoveAvatar),
    }
}

/// What a message asks of the open card.
enum Follow {
    /// Nothing more (applied, or not about it).
    Done,
    /// Its profile is to be asked again.
    Refetch,
}

/// Applies to the card what a message changes of its member.
fn follow(card: &mut MemberCard, user: UserId, message: &ServerMessage) -> Follow {
    let shown = match &mut card.profile {
        Fetched::Shown(profile) => Some(profile),
        Fetched::Waiting | Fetched::Failed(_) => None,
    };
    if let ServerMessage::RoleChanged { user_id, role } = message {
        if let Some(profile) = shown.filter(|_| *user_id == user) {
            profile.role = *role;
        }
        return Follow::Done;
    }
    let ServerMessage::Profile(event) = message else {
        return Follow::Done;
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

/// `fetch_profile` of `user`, answered to the card by `ticket`.
pub(super) fn fetch(server: ServerId, user: UserId, ticket: u64) -> Command {
    Command::Ask {
        server,
        message: ClientMessage::Profile(ProfileRequest::FetchProfile { user_id: user }),
        asked: Asked::Profile(ticket),
    }
}
