//! Conversations on screen (F318, F323, F324): the "Direct messages"
//! section under the channels with its "+", its rows with the other
//! participant (two for a group), an excerpt of the last message and the
//! unread badge, and the right column of a conversation, its participants
//! and what a group offers; the composer replaced (F332, F336). Hidden
//! when the server disables direct messages (F340).

use disvoice_protocol::{ChannelId, ConversationKind, Participant, Status, UserId};

use super::super::home;
use super::super::intent::{CardTarget, DirectIntent, Intent, LevelTarget, NotifyIntent};
use super::super::model::photos::PhotoKey;
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::super::palette::NamedColor;
use super::excerpt::{ExcerptLook, ExcerptPart, message_parts};
use super::{ActionView, MemberView, MembersView, badge, call, groups};
use crate::i18n::{ChatText, DirectLabel, DirectText, GroupLabel, GroupText};
use crate::notify;
use crate::state::conversations::ListedConversation;
use crate::state::rights::ServerRight;
use crate::state::{Entry, ServerState};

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
    /// "+": the member picker (F321), while connected, for whoever sees the
    /// members (F603); its tooltip.
    pub new: Option<(String, Intent)>,
}

/// Row of a conversation (F323).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectRowView {
    /// Place of chat of the conversation.
    pub channel: ChannelId,
    /// Nickname of the other participant, or name of the group (F318).
    pub name: String,
    /// Initials and tint of the other participant, the first other of a
    /// group (F160).
    pub monogram: Monogram,
    /// Their picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// A group's second other participant: the row has two avatars.
    pub second: Option<(Monogram, Option<PhotoKey>)>,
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
    /// Set to "Nothing" (F343): a crossed bell, no unread pill.
    pub muted: bool,
    /// Right click: its "Notifications" menu (F342).
    pub level_menu: Intent,
}

/// In place of the composer where I may not write (F332, F336, F603, F605).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryClosedView {
    /// Why: « Vous ne pouvez pas écrire dans ce canal. », « Vous avez bloqué
    /// {pseudo}. »…
    pub text: String,
    /// « Débloquer », after a block of mine.
    pub unblock: Option<ActionView>,
}

/// The composer of `channel`, replaced, as [`ServerState::entry`] says.
pub(super) fn entry_closed(
    slot: &Slot,
    state: &ServerState,
    channel: ChannelId,
    lang: crate::i18n::Lang,
) -> Option<EntryClosedView> {
    // The other participant's nickname, as the conversation follows it.
    let nickname = |user| {
        let conversation = state.conversations().get(channel);
        conversation
            .and_then(|conversation| conversation.participant(user))
            .map(|participant| participant.nickname.to_string())
            .unwrap_or_default()
    };
    match state.entry(channel) {
        Entry::Open => None,
        Entry::ListedOut => Some(EntryClosedView {
            text: ChatText::ReadOnlyChannel.text(lang),
            unblock: None,
        }),
        Entry::NoPrivate => Some(EntryClosedView {
            text: DirectLabel::ReadOnly.text(lang).to_owned(),
            unblock: None,
        }),
        Entry::Blocked(user) => Some(EntryClosedView {
            text: DirectText::YouBlocked(nickname(user)).text(lang),
            unblock: Some(ActionView {
                label: DirectLabel::Unblock.text(lang).to_owned(),
                intent: Intent::Direct(DirectIntent::Unblock(slot.id, user)),
            }),
        }),
        Entry::ReadOnly(user) => Some(EntryClosedView {
            text: DirectText::CannotWrite(nickname(user)).text(lang),
            unblock: None,
        }),
        Entry::Refused(user) => Some(EntryClosedView {
            text: DirectText::Refuses(nickname(user)).text(lang),
            unblock: None,
        }),
    }
}

/// Name of a conversation: the nickname of the other participant, or the
/// group's, as they are now (F318, F333).
pub(super) fn name(state: &ServerState, conversation: &ListedConversation) -> String {
    conversation.title(state.user_id())
}

/// The section of the displayed server; none when it disables direct
/// messages (F340).
pub(super) fn section(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
) -> Option<DirectSectionView> {
    if !state.serves(ConversationKind::Direct) {
        return None;
    }
    let lang = model.lang();
    let conversations = state.conversations();
    let rows: Vec<DirectRowView> = conversations
        .list()
        .iter()
        .map(|conversation| row(model, slot, state, conversation))
        .collect();
    let read = conversations.pages().is_some();
    Some(DirectSectionView {
        title: DirectLabel::Section.text(lang).to_owned(),
        empty: (read && rows.is_empty()).then(|| DirectLabel::Empty.text(lang).to_owned()),
        more: (conversations.pages() == Some(disvoice_protocol::HistoryState::More)).then(|| {
            (
                DirectLabel::More.text(lang).to_owned(),
                Intent::Direct(DirectIntent::More),
            )
        }),
        new: (slot.is_online() && state.may(ServerRight::SeeMembers)).then(|| {
            (
                GroupLabel::NewConversation.text(lang).to_owned(),
                Intent::Direct(DirectIntent::NewConversation),
            )
        }),
        rows,
    })
}

fn row(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    conversation: &ListedConversation,
) -> DirectRowView {
    let id = conversation.id();
    let name = name(state, conversation);
    let me = state.user_id();
    let mut others = conversation.others(me);
    let face = |participant: &Participant| {
        let nickname = participant.nickname.to_string();
        let photo = model.photo_key(
            state,
            (slot.id, participant.user_id),
            participant.avatar.as_ref(),
        );
        (Monogram::of(&nickname), photo)
    };
    let (monogram, photo) = others
        .next()
        .or_else(|| conversation.participant(me))
        .map_or_else(|| (Monogram::of(&name), None), face);
    let second = match conversation.kind() {
        ConversationKind::Group => others.next().map(face),
        ConversationKind::Direct => None,
    };
    DirectRowView {
        channel: id,
        monogram,
        photo,
        second,
        name,
        excerpt: excerpt(model, state, conversation),
        unread: badge(home::conversation_activity(state, id, model.counting(slot.id)).unread),
        selected: slot.channel == Some(id),
        action: Intent::SelectChannel(id),
        hide: (
            DirectLabel::Hide.text(model.lang()).to_owned(),
            Intent::Direct(DirectIntent::Hide(id)),
        ),
        muted: !notify::counts(model.place_level(slot.id, state, id)),
        level_menu: Intent::Notify(NotifyIntent::OpenMenu(LevelTarget::Place(id))),
    }
}

/// Excerpt of the last message, parsed by the model (F193); « Vous : »
/// before mine, « {pseudo} : » before another's in a group (F323).
fn excerpt(
    model: &AppModel,
    state: &ServerState,
    conversation: &ListedConversation,
) -> Vec<ExcerptPart> {
    let Some(last) = conversation.last_message() else {
        return Vec::new();
    };
    let lang = model.lang();
    let text = message_parts(model.direct.excerpts.get(last.id), state, last, lang);
    let prefix = if last.author_id == state.user_id() {
        DirectLabel::YouPrefix.text(lang).to_owned()
    } else {
        match conversation.kind() {
            ConversationKind::Direct => return text,
            // The nickname of the moment (F333), the message's once gone.
            ConversationKind::Group => GroupText::AuthorPrefix(
                conversation
                    .participant(last.author_id)
                    .map_or(&last.author_nickname, |author| &author.nickname)
                    .to_string(),
            )
            .text(lang),
        }
    };
    let prefix = ExcerptPart {
        text: prefix,
        look: ExcerptLook::Text,
    };
    std::iter::once(prefix).chain(text).collect()
}

/// Right column of a displayed conversation: its participants, me
/// included, with their status if they are seen connected (F323), and
/// the menu of a group's participant to its manager (F380).
pub(super) fn participants(
    model: &AppModel,
    state: &ServerState,
    (slot, conversation): (&Slot, &ListedConversation),
    me: Status,
) -> MembersView {
    let lang = model.lang();
    let server = slot.id;
    let online = slot.is_online();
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
                color: NamedColor::of(state.shown_role(user)),
                name,
                menu: groups::participant_menu(model, state, (server, conversation, user), online),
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
