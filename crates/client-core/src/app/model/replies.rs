//! Replies, model side (F211 to F216): "Reply" and its band, send
//! refused because the targeted message no longer exists, "Notify me
//! when someone replies to my messages" checkbox, and what counts as a reply
//! that notifies me. The counters come from the known state
//! (`UnreadCount.replies` and messages received live); only the model
//! decides whether they count.

use disvoice_protocol::{ChannelId, ChatMessage, ErrorCode, MessageId, QuotedContent, Reply};

use super::super::command::{Command, Purpose};
use super::super::composer::{ReplyTarget, SentReply};
use super::super::intent::ReplyIntent;
use super::super::interface_prefs::ReplyNotice;
use super::super::states::ServerStates;
use super::{AppModel, Slot, mentions_me};
use crate::i18n::{ReplyLabel, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{PlaceInfo, ServerState};

/// Does this message notify me like a mention (F115, F215): it
/// mentions me, or it replies to one of my messages and the box of F216 is
/// ticked. Never my own.
pub(crate) fn notifies_me(state: &ServerState, message: &ChatMessage, notice: ReplyNotice) -> bool {
    mentions_me(state, message) || (notice == ReplyNotice::On && state.replies_to_me(message))
}

/// Last unread message of a channel that notifies me, received during the
/// session (F170): mention, or reply if the box is ticked. In one of my
/// direct messages, every message is personal (F324): its last message,
/// from the other, while it is unread, unless I blocked its author (F337).
pub(crate) fn last_unread_notice(
    state: &ServerState,
    channel: ChannelId,
    notice: ReplyNotice,
) -> Option<&ChatMessage> {
    if let Some(PlaceInfo::Conversation(conversation)) = state.place(channel) {
        let unread = state.unread(channel) > 0;
        return conversation
            .last_message()
            .filter(|last| unread && last.author_id != state.user_id() && state.counts(last));
    }
    let mention = state.last_unread_mention(channel);
    let reply = match notice {
        ReplyNotice::On => state.last_unread_reply(channel),
        ReplyNotice::Off => None,
    };
    mention
        .into_iter()
        .chain(reply)
        .max_by_key(|message| message.id)
}

/// Readable quoted message of a reply, and its content: enough to draw
/// the excerpt of its line from its displayed text (F212, F281).
pub(crate) fn cited(message: &ChatMessage) -> Option<(MessageId, &QuotedContent)> {
    match message.reply.as_ref()? {
        Reply::Available {
            message_id,
            content,
            ..
        } => Some((*message_id, content)),
        Reply::Unavailable => None,
    }
}

/// Did the server refuse a reply because the targeted message
/// no longer exists, or is no longer readable (F211)?
pub(super) fn target_gone(error: &RequestError) -> bool {
    matches!(error, RequestError::Rejected(ErrorCode::NotFound))
}

impl AppModel {
    /// Actions on replies.
    pub(super) fn reply_intent(
        &mut self,
        action: ReplyIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ReplyIntent::Start(id) => self.start_reply(id, states),
            ReplyIntent::Cancel => {
                self.composer.cancel_reply();
            }
            ReplyIntent::ToggleNotice => {
                self.interface.reply_notice = self.interface.reply_notice.toggled();
                return vec![Command::SaveInterface(self.interface.clone())];
            }
        }
        Vec::new()
    }

    /// "Reply" on a loaded message of the displayed channel, server
    /// connected, outside the editing of a message (F211).
    fn start_reply(&mut self, id: MessageId, states: &dyn ServerStates) {
        let Some((server, channel)) = self.current() else {
            return;
        };
        if !self.slot(server).is_some_and(Slot::is_online) {
            return;
        }
        let target = states
            .state(server)
            .and_then(|state| state.loaded_message(channel, id))
            .map(|message| ReplyTarget {
                message: id,
                author_id: message.author_id,
                author: message.author_nickname.to_string(),
            });
        if let Some(target) = target {
            self.composer.start_reply(target);
        }
    }

    /// A message is deleted: the displayed channel's band that targeted it
    /// disappears, the draft stays (F211).
    pub(super) fn reply_target_deleted(&mut self, server: ServerId, message: MessageId) {
        if self.selected() == Some(server) {
            self.composer.reply_target_deleted(message);
        }
    }

    /// Reply not sent (F211): the text comes back into the input. The
    /// targeted message vanished (`not_found`), without the band, with a
    /// separate notice; otherwise with the band, if the send's channel is still
    /// displayed and the targeted message is still loaded there, and the notice
    /// of a failed send.
    pub(super) fn reply_failed(
        &mut self,
        server: ServerId,
        sent: SentReply,
        error: &RequestError,
        states: &dyn ServerStates,
    ) {
        // Shown elsewhere now: the text goes back to its own place.
        if self.current() != Some((server, sent.channel)) {
            return self.send_failed((server, sent.channel), &sent.body, error);
        }
        if target_gone(error) {
            self.composer
                .restore_reply(&sent.body, None, &mut self.revisions);
            self.notice = Some(Translated::new(|lang| {
                ReplyLabel::TargetGone.text(lang).to_owned()
            }));
            return;
        }
        let shown = self.current() == Some((server, sent.channel))
            && states
                .state(server)
                .and_then(|state| state.loaded_message(sent.channel, sent.target.message))
                .is_some();
        let target = shown.then_some(sent.target);
        self.composer
            .restore_reply(&sent.body, target, &mut self.revisions);
        self.request_failed(server, Purpose::Send(sent.channel, sent.body), error);
    }
}
