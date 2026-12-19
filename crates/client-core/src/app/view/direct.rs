//! Direct messages on screen (F323, F324): the "Direct messages" section
//! under the channels, its rows with the other participant, an excerpt of
//! the last message and the unread badge, and the right column of a
//! conversation, its participants.

use disvoice_protocol::{ChannelId, Status, UserId};

use super::super::intent::{CardTarget, DirectIntent, Intent};
use super::super::model::photos::PhotoKey;
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::excerpt::{ExcerptLook, ExcerptPart, first_file, or_file, parts, shown_of};
use super::{MemberView, MembersView, badge, call};
use crate::i18n::{DirectLabel, DirectText};
use crate::state::ServerState;
use crate::state::conversations::DirectConversation;

/// "Direct messages" section of the displayed server (F323).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectSectionView {
    /// « Messages privés ».
    pub title: String,
    /// My conversations not hidden, newest first.
    pub rows: Vec<DirectRowView>,
    /// « Aucun message privé. », once the list is read and empty.
    pub empty: Option<String>,
    /// « Voir plus » while older conversations are left; a click sends
    /// [`DirectIntent::More`].
    pub more: Option<(String, Intent)>,
}

/// Row of a conversation (F323).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectRowView {
    /// Place of chat of the conversation.
    pub channel: ChannelId,
    /// Nickname of the other participant.
    pub name: String,
    /// Initials and tint of the other participant (F160).
    pub monogram: Monogram,
    /// Their picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// Excerpt of the last message (F193), « Vous : » before mine; empty
    /// without a message.
    pub excerpt: Vec<ExcerptPart>,
    /// Unread messages, drawn in the colour of the mentions: a direct
    /// message is always personal (F324).
    pub unread: Option<String>,
    /// The displayed conversation.
    pub selected: bool,
    /// A click shows the conversation, as a channel.
    pub action: Intent,
    /// « Masquer » and what it sends (F325).
    pub hide: (String, Intent),
}

/// Name of a conversation: the nickname of the other participant, as it
/// is now (F333).
pub(super) fn name(state: &ServerState, conversation: &DirectConversation) -> String {
    conversation
        .other(state.user_id())
        .map(|other| other.nickname.to_string())
        .unwrap_or_default()
}

/// The section of the displayed server.
pub(super) fn section(model: &AppModel, slot: &Slot, state: &ServerState) -> DirectSectionView {
    let lang = model.lang();
    let conversations = state.conversations();
    let rows: Vec<DirectRowView> = conversations
        .list()
        .iter()
        .map(|conversation| row(model, slot, state, conversation))
        .collect();
    let read = conversations.pages().is_some();
    DirectSectionView {
        title: DirectLabel::Section.text(lang).to_owned(),
        empty: (read && rows.is_empty()).then(|| DirectLabel::Empty.text(lang).to_owned()),
        more: (conversations.pages() == Some(disvoice_protocol::HistoryState::More)).then(|| {
            (
                DirectLabel::More.text(lang).to_owned(),
                Intent::Direct(DirectIntent::More),
            )
        }),
        rows,
    }
}

fn row(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    conversation: &DirectConversation,
) -> DirectRowView {
    let id = conversation.id();
    let name = name(state, conversation);
    let other = conversation.other(state.user_id());
    DirectRowView {
        channel: id,
        monogram: Monogram::of(&name),
        photo: other.and_then(|other| {
            model.photo_key(state, (slot.id, other.user_id), other.avatar.as_ref())
        }),
        name,
        excerpt: excerpt(model, state, conversation),
        unread: badge(state.unread(id)),
        selected: slot.channel == Some(id),
        action: Intent::SelectChannel(id),
        hide: (
            DirectLabel::Hide.text(model.lang()).to_owned(),
            Intent::Direct(DirectIntent::Hide(id)),
        ),
    }
}

/// Excerpt of the last message, parsed by the model (F193); « Vous : »
/// before mine.
fn excerpt(
    model: &AppModel,
    state: &ServerState,
    conversation: &DirectConversation,
) -> Vec<ExcerptPart> {
    let Some(last) = conversation.last_message() else {
        return Vec::new();
    };
    let content = &last.content;
    let text = or_file(
        model
            .direct
            .excerpts
            .get(last.id)
            .map(|excerpt| parts(excerpt, &shown_of(state, last)))
            .unwrap_or_default(),
        content.body_text(),
        first_file(last),
    );
    if last.author_id != state.user_id() {
        return text;
    }
    let you = ExcerptPart {
        text: DirectLabel::YouPrefix.text(model.lang()).to_owned(),
        look: ExcerptLook::Text,
    };
    std::iter::once(you).chain(text).collect()
}

/// Right column of a displayed conversation: its participants, me
/// included, with their status if they are seen connected (F323).
pub(super) fn participants(
    model: &AppModel,
    state: &ServerState,
    (server, conversation): (crate::servers::ServerId, &DirectConversation),
    me: Status,
) -> MembersView {
    let lang = model.lang();
    let members: Vec<MemberView> = conversation
        .participants()
        .iter()
        .map(|participant| {
            let user = participant.user_id;
            let name = participant.nickname.to_string();
            MemberView {
                user,
                card: CardTarget::new(server, user),
                monogram: Monogram::of(&name),
                photo: model.photo_key(state, (server, user), participant.avatar.as_ref()),
                activity: state
                    .voice_channel_of(user)
                    .and_then(|channel| call::in_voice(state, channel, lang)),
                status: status(state, user, me),
                name,
            }
        })
        .collect();
    MembersView {
        title: DirectText::Participants(members.len()).text(lang),
        members,
    }
}

/// Status a participant shows: mine of the moment, theirs if they are in
/// the online list, otherwise seen offline (F286).
fn status(state: &ServerState, user: UserId, me: Status) -> Status {
    if user == state.user_id() {
        return me;
    }
    super::member_card::shown_status(state, user).unwrap_or(Status::Invisible)
}
