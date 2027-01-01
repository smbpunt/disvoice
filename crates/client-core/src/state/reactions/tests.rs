//! Reactions state under events, in every order (F206,
//! F207, F209, F210).

use crate::state::Role;
use disvoice_protocol::{
    ChannelFormatting, ChannelInfo, ChannelKind, ChannelName, ChatMessage, History, HistoryAnchor,
    HistoryMode, HistoryState, MentionSet, MessageBody, Nickname, PinState, PinnedMessages,
    Position, ServerAccess, ServerMessage, ServerName, ServerSnapshot, Timestamp, VideoLimits,
};

use super::super::ServerState;
use super::*;
use crate::connection::Welcome;

fn id<M>(value: u64) -> disvoice_protocol::Id<M> {
    disvoice_protocol::Id::new(value).unwrap()
}

fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

fn state() -> ServerState {
    let channel = ChannelInfo {
        id: id(1),
        category_id: None,
        name: ChannelName::new("général").unwrap(),
        kind: ChannelKind::Text,
        position: Position(0),
        history: HistoryMode::default(),
        formatting: ChannelFormatting::Enabled,
        can: crate::state::rights::fixtures::starting(
            crate::state::Role::Member,
            disvoice_protocol::ChannelType::Text,
        ),
        own_settings: None,
        keep_files: disvoice_protocol::Retention::default(),
        keep_messages: disvoice_protocol::Retention::default(),
    };
    ServerState::from_welcome(&Welcome {
        user_id: id(1),
        nickname: disvoice_protocol::Nickname::new("moi").unwrap(),
        server: ServerSnapshot {
            roles: crate::state::role::fixtures::roles(Role::Member),
            playbacks: Vec::new(),
            webcams: Vec::new(),
            video_limits: VideoLimits::default(),
            priority_attenuation_percent: disvoice_protocol::PriorityAttenuation::DEFAULT,
            file_limits: disvoice_protocol::FileLimits::default(),
            gif_library: disvoice_protocol::GifLibraryState::default(),
            storage_alert: disvoice_protocol::StorageAlert::None,
            member_count: Some(disvoice_protocol::MemberCount::new(1).unwrap()),
            profile_features: disvoice_protocol::ProfileFeatures::default(),
            photo: None,
            theme: None,
            features: disvoice_protocol::ServerFeatures::default(),
            direct_peers: disvoice_protocol::DirectPeers::default(),
            shares: Vec::new(),
            name: ServerName::new("Serveur").unwrap(),
            access: ServerAccess::Public,
            categories: Vec::new(),
            channels: vec![channel],
            users: Vec::new(),
            voice_states: Vec::new(),
            unread: Vec::new(),
        },
        file_token: disvoice_protocol::FileToken::from_bytes([7; 32]),
        direct_policy: disvoice_protocol::DirectPolicy::Everyone,
        blocked: disvoice_protocol::BlockedIds::default(),
    })
}

fn message(value: u64) -> ChatMessage {
    ChatMessage {
        mentions: MentionSet::none(),
        id: id(value),
        channel_id: id(1),
        author_id: id(2),
        author_role: disvoice_protocol::RoleId::new(2).unwrap(),
        author_nickname: Nickname::new("bob").unwrap(),
        author_avatar: None,
        content: disvoice_protocol::MessageContent::text(MessageBody::new("texte").unwrap()),
        created_at: Timestamp(0),
        edited_at: None,
        pin: PinState::Unpinned,
        reply: None,
        link_preview: None,
    }
}

fn reaction(message: u64, text: &str, count: u32, own: OwnReaction) -> MessageReaction {
    MessageReaction {
        message_id: id(message),
        emoji: emoji(text),
        count: ReactionCount(count),
        own,
    }
}

/// History page requested then received: `ids` from newest to
/// oldest, with these reactions.
fn page(
    state: &mut ServerState,
    anchor: HistoryAnchor,
    ids: &[u64],
    reactions: Vec<MessageReaction>,
) {
    state.history_requested(id(1), anchor);
    state.apply(&ServerMessage::History(History {
        channel_id: id(1),
        messages: ids.iter().map(|value| message(*value)).collect(),
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions,
        pins: PinnedMessages::default(),
    }));
}

/// Thread loaded with three messages, 10, 11 and 12, and these reactions.
fn loaded(reactions: Vec<MessageReaction>) -> ServerState {
    let mut state = state();
    page(&mut state, HistoryAnchor::Latest, &[12, 11, 10], reactions);
    state
}

fn changed(
    message: u64,
    text: &str,
    user: u64,
    change: ReactionChange,
    count: u32,
) -> ServerMessage {
    ServerMessage::ReactionChanged {
        channel_id: id(1),
        message_id: id(message),
        emoji: emoji(text),
        user_id: id(user),
        change,
        count: ReactionCount(count),
    }
}

/// Badges of a message: emoji, count, mine.
fn chips(state: &ServerState, message: u64) -> Vec<(&'static str, u32, bool)> {
    state
        .reactions(id(1), id(message))
        .iter()
        .map(|chip| (chip.emoji.as_str(), chip.count, chip.mine))
        .collect()
}

use OwnReaction::{None as Not, Reacted};
use ReactionChange::{Added, Removed};

/// F206: `history` gives the badges in its order, my reaction
/// included, for the messages of its page only.
#[test]
fn history_gives_the_chips_in_its_order() {
    let state = loaded(vec![
        reaction(11, "🎉", 2, Not),
        reaction(11, "👍", 1, Reacted),
        reaction(99, "😄", 1, Not),
    ]);
    assert_eq!(chips(&state, 11), [("🎉", 2, false), ("👍", 1, true)]);
    assert!(chips(&state, 10).is_empty());
    assert!(chips(&state, 99).is_empty());
}

/// F206, F207: a new emoji goes to the end, a count that changes does not
/// move anything, my reaction follows my additions and removals; at 0, the
/// badge disappears, and comes back at the end.
#[test]
fn live_changes_keep_the_order_and_append_new_emojis() {
    let mut state = loaded(vec![reaction(11, "🎉", 1, Not)]);
    state.apply(&changed(11, "👍", 3, Added, 1));
    state.apply(&changed(11, "😄", 1, Added, 1));
    assert_eq!(
        chips(&state, 11),
        [("🎉", 1, false), ("👍", 1, false), ("😄", 1, true)]
    );
    state.apply(&changed(11, "🎉", 1, Added, 2));
    assert_eq!(chips(&state, 11)[0], ("🎉", 2, true));
    state.apply(&changed(11, "🎉", 4, Removed, 1));
    assert_eq!(chips(&state, 11)[0], ("🎉", 1, true), "un autre se retire");
    state.apply(&changed(11, "🎉", 1, Removed, 0));
    assert_eq!(chips(&state, 11), [("👍", 1, false), ("😄", 1, true)]);
    state.apply(&changed(11, "🎉", 5, Added, 1));
    assert_eq!(chips(&state, 11)[2], ("🎉", 1, false));
}

/// Protocol: `count` at 0 for an unknown badge creates nothing.
#[test]
fn a_zero_count_never_creates_a_chip() {
    let mut state = loaded(Vec::new());
    state.apply(&changed(10, "👍", 2, Removed, 0));
    assert!(chips(&state, 10).is_empty());
}

/// F210: `reaction_cleared` removes the badge for everyone; an absent
/// emoji changes nothing.
#[test]
fn a_cleared_emoji_disappears() {
    let mut state = loaded(vec![
        reaction(10, "👍", 3, Reacted),
        reaction(10, "🎉", 1, Not),
    ]);
    let cleared = |text| ServerMessage::ReactionCleared {
        channel_id: id(1),
        message_id: id(10),
        emoji: emoji(text),
    };
    state.apply(&cleared("😄"));
    state.apply(&cleared("👍"));
    assert_eq!(chips(&state, 10), [("🎉", 1, false)]);
}

/// F207: deleting a message deletes its reactions; an event
/// arriving afterwards (known limit: `message_deleted` can overtake)
/// is ignored, as for an unknown message.
#[test]
fn a_deleted_or_unknown_message_has_no_chips() {
    let mut state = loaded(vec![reaction(12, "👍", 1, Not)]);
    state.apply(&ServerMessage::MessageDeleted {
        channel_id: id(1),
        message_id: id(12),
    });
    assert!(chips(&state, 12).is_empty());
    state.apply(&changed(12, "👍", 3, Added, 2));
    state.apply(&changed(77, "👍", 3, Added, 1));
    assert!(chips(&state, 12).is_empty());
    assert!(chips(&state, 77).is_empty());
}

/// An edited message keeps its reactions.
#[test]
fn an_edited_message_keeps_its_chips() {
    let mut state = loaded(vec![reaction(10, "👍", 2, Reacted)]);
    let mut edited = message(10);
    edited.content = disvoice_protocol::MessageContent::text(MessageBody::new("corrigé").unwrap());
    edited.edited_at = Some(Timestamp(5));
    state.apply(&ServerMessage::MessageEdited { message: edited });
    assert_eq!(chips(&state, 10), [("👍", 2, true)]);
}

/// F214: detached window, a message outside it has no
/// reactions; the page that loads it brings its own.
#[test]
fn a_message_out_of_the_window_waits_for_its_page() {
    let mut state = state();
    state.history_requested(id(1), HistoryAnchor::Around { message_id: id(5) });
    state.apply(&ServerMessage::History(History {
        channel_id: id(1),
        messages: vec![message(6), message(5), message(4)],
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    }));
    state.apply(&ServerMessage::MessageCreated {
        message: message(40),
    });
    state.apply(&changed(40, "👍", 3, Added, 1));
    assert!(chips(&state, 40).is_empty());
    state.apply(&changed(5, "👍", 3, Added, 1));
    assert_eq!(chips(&state, 5), [("👍", 1, false)]);
}

/// `history` replaces the state of its messages: what was missed or
/// received out of order is corrected on reload.
#[test]
fn history_replaces_what_was_known() {
    let mut state = loaded(vec![reaction(10, "👍", 1, Not)]);
    // Two reactions to the same emoji broadcast in reverse order: the
    // count shown is the second-to-last, without blocking anything.
    state.apply(&changed(10, "👍", 3, Added, 3));
    state.apply(&changed(10, "👍", 4, Added, 2));
    assert_eq!(chips(&state, 10), [("👍", 2, false)]);
    page(
        &mut state,
        HistoryAnchor::Latest,
        &[12, 11, 10],
        vec![reaction(10, "🎉", 1, Reacted), reaction(10, "👍", 3, Not)],
    );
    assert_eq!(chips(&state, 10), [("🎉", 1, true), ("👍", 3, false)]);
}

/// A late page, ignored by the window, does not touch the
/// reactions.
#[test]
fn an_ignored_page_changes_nothing() {
    let mut state = loaded(vec![reaction(10, "👍", 1, Not)]);
    state.apply(&ServerMessage::History(History {
        channel_id: id(1),
        messages: vec![message(10)],
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: PinnedMessages::default(),
    }));
    assert_eq!(chips(&state, 10), [("👍", 1, false)]);
}

/// F205: two skin tones of the same emoji make two badges.
#[test]
fn two_skin_tones_are_two_chips() {
    let state = loaded(vec![
        reaction(10, "👍", 1, Not),
        reaction(10, "👍🏽", 2, Reacted),
    ]);
    assert_eq!(chips(&state, 10), [("👍", 1, false), ("👍🏽", 2, true)]);
}

/// F214: an `around` page replaces the window; the reactions of the
/// messages that leave it are forgotten.
#[test]
fn a_page_around_forgets_the_reactions_left_behind() {
    let mut state = loaded(vec![reaction(12, "👍", 1, Not)]);
    state.history_requested(id(1), HistoryAnchor::Around { message_id: id(5) });
    state.apply(&ServerMessage::History(History {
        channel_id: id(1),
        messages: vec![message(6), message(5), message(4)],
        older: HistoryState::More,
        newer: HistoryState::More,
        reactions: vec![reaction(5, "🎉", 1, Not)],
        pins: PinnedMessages::default(),
    }));
    assert!(chips(&state, 12).is_empty());
    assert_eq!(chips(&state, 5), [("🎉", 1, false)]);
}
