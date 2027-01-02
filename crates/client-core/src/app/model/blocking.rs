//! Blocking, refusal and what the server enables, on the model's side
//! (F335 to F340): « Bloquer » and « Débloquer » from a card, the
//! composer or the "Profile" tab; « Refuser les messages privés »; the
//! list of my blocked members; the features changed live. Every choice
//! enters the state only on the server's `ack` (`Command::Chosen`): the
//! server stays the judge, the client shows.

use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationKind, DirectEvent, DirectPolicy, DirectRequest,
    ErrorCode, MessageBody, ServerMessage,
};

use super::super::command::{Asked, Command, Purpose};
use super::super::composer::before;
use super::super::intent::{FilesIntent, GifIntent, Intent, PinIntent, ReactIntent, ReplyIntent};
use super::super::modal::Modal;
use super::super::panels::direct::BlockedReading;
use super::super::panels::profile::PartState;
use super::super::states::ServerStates;
use super::member_picker::PickFor;
use super::profile::profile_page;
use super::{AppModel, Slot};
use crate::i18n::{ChatText, ConnectionText, ProfileText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::rights::ChannelAction;
use crate::state::{DirectChoice, ServerState};

impl AppModel {
    /// « Bloquer » or « Débloquer » a member of `server`, while
    /// connected; never myself (F335).
    pub(super) fn choose_block(
        &mut self,
        server: ServerId,
        choice: DirectChoice,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let online = self.slot(server).is_some_and(Slot::is_online);
        let Some(state) = states.state(server).filter(|_| online) else {
            return Vec::new();
        };
        let user = match choice {
            DirectChoice::Block(user) | DirectChoice::Unblock(user) => user,
            DirectChoice::Policy(_) => return Vec::new(),
        };
        if user == state.user_id() {
            return Vec::new();
        }
        vec![choice_request(server, choice)]
    }

    /// Would `intent` add to the displayed place what I may not add there?
    /// Nothing leaves then: not where its composer is replaced (F332, F336,
    /// F603, F605).
    pub(super) fn adds_nothing(&self, intent: &Intent, states: &dyn ServerStates) -> bool {
        let Some(((server, channel), needed)) = self.current().zip(needed(intent)) else {
            return false;
        };
        let state = states.state(server);
        state.is_some_and(|state| !state.may_in(channel, needed))
    }

    /// `intent` leaves nothing: a channel where I may not do it says so, like
    /// the refusal of the server (F605), my draft kept. A conversation says it
    /// in place of its composer.
    pub(super) fn refused_there(
        &mut self,
        intent: &Intent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let in_channel = self.current().is_some_and(|(server, place)| {
            let state = states.state(server);
            state.is_some_and(|state| state.channel(place).is_some())
        });
        if in_channel {
            let refused = RequestError::Rejected(ErrorCode::Forbidden);
            match (intent, needed(intent).and_then(missing)) {
                (Intent::SendDraft, _) => self.writing_failed(ChatText::SendFailed, &refused),
                (_, Some(why)) => self.say(|_| &why),
                (_, None) => {
                    let zone = self.zone;
                    self.say(|_| ConnectionText::Request(refused.clone(), zone));
                }
            }
        }
        Vec::new()
    }

    /// A message not sent: its text back in the draft of its place, kept
    /// apart if another place is shown now (never in a public channel; a
    /// place gone keeps it until it returns); « MP impossible. » alone,
    /// without any other detail (F336), or the reason after "Message not
    /// sent".
    pub(super) fn send_failed(
        &mut self,
        place: (ServerId, ChannelId),
        body: &MessageBody,
        error: &RequestError,
    ) {
        if self.current() == Some(place) {
            self.composer.restore(body, &mut self.revisions);
        } else {
            let kept = self.drafts.entry(place).or_default();
            *kept = before(body.as_str(), kept);
        }
        if *error == RequestError::Rejected(ErrorCode::DirectUnavailable) {
            self.direct_failed(error);
        } else {
            self.writing_failed(ChatText::SendFailed, error);
        }
    }

    /// A message or an edit refused. `forbidden` there is the right to write,
    /// gone while it was on its way (F605), and not a rule of the admins.
    pub(super) fn writing_failed(&mut self, failed: fn(String) -> ChatText, error: &RequestError) {
        if is_forbidden(error) {
            self.say(|lang| failed(ChatText::CannotWrite.text(lang)));
        } else {
            self.chat_failed(failed, error);
        }
    }

    /// « Refuser les messages privés » checked or unchecked on the server
    /// of the "Profile" tab (F339): the opposite of what the server holds,
    /// one request at a time.
    pub(super) fn toggle_refuse_direct(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = profile_page(&mut self.panel).and_then(|page| page.server()) else {
            return Vec::new();
        };
        let online = self.slot(server).is_some_and(Slot::is_online);
        let Some(state) = states.state(server).filter(|_| online) else {
            return Vec::new();
        };
        let policy = match state.direct_policy() {
            DirectPolicy::Everyone | DirectPolicy::Unknown => DirectPolicy::Nobody,
            DirectPolicy::Nobody => DirectPolicy::Everyone,
        };
        let Some(mine) = profile_page(&mut self.panel).and_then(|page| page.mine_on(server)) else {
            return Vec::new();
        };
        if mine.direct.policy == PartState::Saving {
            return Vec::new();
        }
        mine.direct.policy = PartState::Saving;
        vec![choice_request(server, DirectChoice::Policy(policy))]
    }

    /// The server's answer to a choice: acknowledged, it enters the state
    /// and the list of the tab is read again; refused, the tab or the
    /// banner says why (« Vous avez déjà bloqué 100 membres. »).
    pub(super) fn choice_answered(
        &mut self,
        server: ServerId,
        choice: DirectChoice,
        result: Result<(), RequestError>,
    ) -> Vec<Command> {
        match (choice, result) {
            (DirectChoice::Policy(_), result) => {
                let zone = self.zone;
                let now = self.storage.clock.now();
                let shown = profile_page(&mut self.panel).and_then(|page| page.mine_on(server));
                match (shown, &result) {
                    (Some(mine), Ok(())) => mine.direct.policy = PartState::Saved(now),
                    (Some(mine), Err(error)) => {
                        mine.direct.policy = PartState::Failed(refusal(error, zone));
                    }
                    (None, Ok(())) => {}
                    (None, Err(error)) => self.policy_failed(error),
                }
                result.map_or_else(
                    |_| Vec::new(),
                    |()| vec![Command::Chosen { server, choice }],
                )
            }
            (DirectChoice::Block(_) | DirectChoice::Unblock(_), Ok(())) => {
                let mut commands = vec![Command::Chosen { server, choice }];
                commands.extend(self.read_blocked(server));
                commands
            }
            (DirectChoice::Block(_) | DirectChoice::Unblock(_), Err(error)) => {
                self.direct_failed(&error);
                Vec::new()
            }
        }
    }

    /// My refusal not saved, the tab closed: said in the banner.
    fn policy_failed(&mut self, error: &RequestError) {
        let why = refusal(error, self.zone);
        self.say(move |lang| ProfileText::NotSaved(why.text(lang).to_owned()));
    }

    /// Asks the list of my blocked members, if the "Profile" tab shows
    /// `server`; an older answer is then ignored.
    pub(super) fn read_blocked(&mut self, server: ServerId) -> Vec<Command> {
        let ticket = self.revisions.next();
        let Some(mine) = profile_page(&mut self.panel).and_then(|page| page.mine_on(server)) else {
            return Vec::new();
        };
        mine.direct.ticket = ticket;
        vec![Command::Ask {
            server,
            message: ClientMessage::Direct(DirectRequest::FetchBlocked),
            asked: Asked::Blocked(ticket),
        }]
    }

    /// The list of my blocked members, taken if the tab waits for it.
    pub(super) fn blocked_arrived(
        &mut self,
        server: ServerId,
        ticket: u64,
        result: Result<ServerMessage, RequestError>,
    ) -> Vec<Command> {
        let zone = self.zone;
        let Some(mine) = profile_page(&mut self.panel)
            .and_then(|page| page.mine_on(server))
            .filter(|mine| mine.direct.ticket == ticket)
        else {
            return Vec::new();
        };
        mine.direct.blocked = match result {
            Ok(ServerMessage::Direct(DirectEvent::BlockedUsers { users, .. })) => {
                BlockedReading::Read(users.as_slice().to_vec())
            }
            Ok(other) => {
                tracing::debug!("unexpected answer to fetch_blocked: {other:?}");
                BlockedReading::Failed(refusal(&RequestError::Interrupted, zone))
            }
            Err(error) => BlockedReading::Failed(refusal(&error, zone)),
        };
        Vec::new()
    }

    /// The server enabled or disabled its features (F340), already in
    /// the state: what is gone closes (displayed place, picker, name,
    /// question), and a list started over is asked again.
    pub(super) fn features_changed(
        &mut self,
        server: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        self.close_unserved(server, state);
        // The history of the places gone is asked again if they return.
        if let Some(slot) = self.slot_mut(server) {
            slot.fetched.retain(|place| state.place(*place).is_some());
            slot.loading.retain(|place| state.place(*place).is_some());
        }
        let mut commands = Vec::new();
        let listed = state.conversations().pages().is_some();
        if state.serves(ConversationKind::Direct) && !listed {
            commands.extend(self.conversations_again(server));
        }
        self.ensure_channel(server, states);
        if self.selected() == Some(server) {
            commands.extend(self.refresh_current(states));
        }
        commands
    }

    /// The picker, or the question to leave a group, about a conversation
    /// the server no longer serves, close.
    fn close_unserved(&mut self, server: ServerId, state: &ServerState) {
        let gone = |channel| !state.conversations().knows(channel);
        let stale = match self.picker() {
            Some(picker) if picker.server == server => match picker.purpose {
                // Several ticked would make a group.
                PickFor::New => {
                    !state.serves(ConversationKind::Direct)
                        || (!state.serves(ConversationKind::Group) && picker.chosen.len() > 1)
                }
                PickFor::Add(channel) => gone(channel),
            },
            Some(_) | None => false,
        };
        if stale {
            self.close_panel();
        }
        if let Some(Modal::ConfirmLeave(shown, channel)) = self.modals.front().cloned()
            && shown == server
            && gone(channel)
        {
            self.modals.withdraw(&Modal::ConfirmLeave(shown, channel));
        }
    }
}

/// What `intent` needs in the displayed place, if it adds to it: a message,
/// a file, a GIF, an edit, a reply, a reaction from the menu, a pin. Removing
/// mine needs nothing (my message, my reaction), nor does an unpin.
fn needed(intent: &Intent) -> Option<ChannelAction> {
    match intent {
        Intent::SendDraft
        | Intent::StartEdit(_)
        | Intent::Files(FilesIntent::Attach(_))
        | Intent::Gifs(GifIntent::Send(_))
        | Intent::Reply(ReplyIntent::Start(_))
        | Intent::React(ReactIntent::OpenForDraft) => Some(ChannelAction::Write),
        Intent::React(ReactIntent::OpenForMessage(_)) => Some(ChannelAction::React),
        Intent::Pins(PinIntent::Pin(_)) => Some(ChannelAction::Pin),
        _ => None,
    }
}

/// Why what needs `right` does not leave, in words of its own.
fn missing(right: ChannelAction) -> Option<ChatText> {
    match right {
        ChannelAction::Write => Some(ChatText::CannotWrite),
        ChannelAction::React => Some(ChatText::CannotReact),
        ChannelAction::SendFiles
        | ChannelAction::MentionEveryone
        | ChannelAction::ShareScreen
        | ChannelAction::TurnWebcamOn
        | ChannelAction::LaunchPlayback
        | ChannelAction::ControlPlayback
        | ChannelAction::Pin
        | ChannelAction::Unpin
        | ChannelAction::ClearReaction => None,
    }
}

/// Did the server refuse for want of a right?
pub(super) fn is_forbidden(error: &RequestError) -> bool {
    *error == RequestError::Rejected(ErrorCode::Forbidden)
}

/// The request of a choice, whose `ack` comes back to the model.
fn choice_request(server: ServerId, choice: DirectChoice) -> Command {
    Command::Request {
        server,
        message: ClientMessage::Direct(choice.request()),
        purpose: Purpose::Choice(choice),
    }
}

/// A refusal, in the words of the connection: « MP impossible. »,
/// « Vous avez déjà bloqué 100 membres. »…
fn refusal(error: &RequestError, zone: crate::app::time::TimeZoneChoice) -> Translated {
    let error = error.clone();
    Translated::new(move |lang| ConnectionText::Request(error.clone(), zone).text(lang))
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::MessageId;

    use super::*;

    /// Reacting asks the right to react, never the one to write, which
    /// replying and editing ask.
    #[test]
    fn reacting_and_replying_need_two_rights() {
        let id = MessageId::new(7).unwrap();
        for (intent, right) in [
            (
                Intent::React(ReactIntent::OpenForMessage(id)),
                Some(ChannelAction::React),
            ),
            (
                Intent::Reply(ReplyIntent::Start(id)),
                Some(ChannelAction::Write),
            ),
            (Intent::StartEdit(id), Some(ChannelAction::Write)),
            (Intent::SendDraft, Some(ChannelAction::Write)),
            (Intent::Pins(PinIntent::Pin(id)), Some(ChannelAction::Pin)),
            (Intent::Pins(PinIntent::Unpin(id)), None),
            (Intent::DeleteMessage(id), None),
        ] {
            assert_eq!(needed(&intent), right, "{intent:?}");
        }
    }
}
