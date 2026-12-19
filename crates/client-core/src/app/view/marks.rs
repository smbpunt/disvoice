//! What a displayed conversation adds to its thread (F320, F327, F328):
//! "Seen" under the last of my messages another read, the discreet lines
//! of a group under the message that was the last loaded when they came,
//! and who writes under the thread. Nicknames are those of the moment
//! (F333).

use disvoice_protocol::{ChannelId, ChatMessage, ConversationKind, MessageId};

use super::super::model::AppModel;
use crate::i18n::{GroupLabel, GroupText, Lang};
use crate::servers::ServerId;
use crate::state::conversations::ListedConversation;
use crate::state::{PlaceInfo, ServerState};

/// Nicknames named before "and {n} others" (F328).
const SEEN_NAMED: usize = 3;

/// What the thread of a place shows besides its messages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Marks {
    /// "Seen" and the message it stands under.
    pub(super) seen: Option<(MessageId, String)>,
    /// Discreet lines before any loaded message.
    pub(super) lead: Vec<String>,
    /// Discreet lines, under their message.
    pub(super) under: Vec<(MessageId, String)>,
    /// Who writes.
    pub(super) typing: Option<String>,
}

impl Marks {
    /// The lines under `message`.
    pub(super) fn lines_under(&self, message: MessageId) -> Vec<String> {
        self.under
            .iter()
            .filter(|(under, _)| *under == message)
            .map(|(_, line)| line.clone())
            .collect()
    }

    /// "Seen" if it stands under `message`.
    pub(super) fn seen_under(&self, message: MessageId) -> Option<String> {
        self.seen
            .as_ref()
            .filter(|(under, _)| *under == message)
            .map(|(_, text)| text.clone())
    }
}

/// The marks of `channel` on `server`; none for a channel.
pub(super) fn marks(
    model: &AppModel,
    state: &ServerState,
    (server, channel): (ServerId, ChannelId),
    messages: &[&ChatMessage],
) -> Marks {
    let Some(PlaceInfo::Conversation(conversation)) = state.place(channel) else {
        return Marks::default();
    };
    let lang = model.lang();
    let (lead, under) = placed(model, messages);
    let now = model.storage.clock.now();
    let writers: Vec<String> = model
        .direct
        .typing
        .writers((server, channel), now)
        .into_iter()
        .filter_map(|user| conversation.participant(user))
        .map(|participant| participant.nickname.to_string())
        .collect();
    Marks {
        seen: seen(state, conversation, messages, lang),
        lead,
        under,
        typing: (!writers.is_empty()).then(|| GroupText::Typing(writers).text(lang)),
    }
}

/// "Seen" (F328): « Vu » in a direct message; « Vu par » and the readers
/// in a group.
fn seen(
    state: &ServerState,
    conversation: &ListedConversation,
    messages: &[&ChatMessage],
    lang: Lang,
) -> Option<(MessageId, String)> {
    let me = state.user_id();
    let mine = messages
        .iter()
        .filter(|message| message.author_id == me)
        .map(|message| message.id);
    let receipt = conversation.receipt(me, mine)?;
    let text = match conversation.kind() {
        ConversationKind::Direct => GroupLabel::Seen.text(lang).to_owned(),
        ConversationKind::Group => {
            let more = receipt.readers.len().saturating_sub(SEEN_NAMED);
            let named = receipt
                .readers
                .iter()
                .take(SEEN_NAMED)
                .map(|reader| reader.nickname.to_string())
                .collect();
            GroupText::SeenBy(named, more).text(lang)
        }
    };
    Some((receipt.message, text))
}

/// The discreet lines of the displayed group, each under the last loaded
/// message not newer than the one it came after.
fn placed(model: &AppModel, messages: &[&ChatMessage]) -> (Vec<String>, Vec<(MessageId, String)>) {
    let lang = model.lang();
    let mut lead = Vec::new();
    let mut under = Vec::new();
    for notice in &model.direct.notices {
        let line = notice.text.text(lang);
        let anchor = notice.after.and_then(|after| {
            messages
                .iter()
                .rev()
                .find(|message| message.id <= after)
                .map(|message| message.id)
        });
        match anchor {
            Some(message) => under.push((message, line)),
            None => lead.push(line),
        }
    }
    (lead, under)
}
