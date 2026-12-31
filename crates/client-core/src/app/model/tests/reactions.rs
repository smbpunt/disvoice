//! Interface-side reactions: pills (F206), click that adds or removes
//! (F207), "who reacted" tooltip (F208), limit of 5 announced by the
//! picker and server refusal (F209), an admin's "Remove" (F210).

use crate::state::Role;
use disvoice_protocol::{
    ClientMessage, Emoji, ErrorCode, History, HistoryState, MessageReaction, OwnReaction,
    PinnedMessages, ReactionChange, ReactionCount, ServerMessage,
};

use super::{ANNONCES, BOB, Harness, ME, channel, message, message_id, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, ReactIntent};
use crate::app::view::{ChatView, PickerContent, ReactionsView};
use crate::servers::{RequestError, ServerId};

pub(super) const SERVER: ServerId = ServerId(1);
/// Message from bob that carries the reactions.
pub(super) const POST: u64 = 10;
/// Texte de F209.
pub(super) const LIMIT: &str = "Ce message a déjà 5 réactions différentes.";

pub(super) fn emoji(text: &str) -> Emoji {
    Emoji::new(text).unwrap()
}

pub(super) fn reaction(text: &str, count: u32, own: OwnReaction) -> MessageReaction {
    MessageReaction {
        message_id: message_id(POST),
        emoji: emoji(text),
        count: ReactionCount(count),
        own,
    }
}

/// Displayed server, "annonces" loaded: bob's message, then mine,
/// with these reactions on the first.
pub(super) fn harness(role: Role, reactions: Vec<MessageReaction>) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    harness.message(
        SERVER,
        ServerMessage::History(History {
            channel_id: channel(ANNONCES),
            messages: vec![
                message(POST + 1, ANNONCES, ME),
                message(POST, ANNONCES, BOB),
            ],
            older: HistoryState::Complete,
            newer: HistoryState::Complete,
            reactions,
            pins: PinnedMessages::default(),
        }),
    );
    harness
}

pub(super) fn chat(harness: &Harness) -> ChatView {
    harness
        .server_view()
        .chat()
        .cloned()
        .expect("displayed chat")
}

pub(super) fn reactions(harness: &Harness) -> ReactionsView {
    let chat = chat(harness);
    let post = chat
        .messages
        .iter()
        .find(|shown| shown.id == message_id(POST));
    post.expect("loaded message").reactions.clone()
}

/// Pills: emoji, count, mine.
fn chips(harness: &Harness) -> Vec<(&'static str, String, bool)> {
    let view = reactions(harness);
    view.chips
        .into_iter()
        .map(|chip| (chip.emoji.as_str(), chip.count, chip.mine))
        .collect()
}

pub(super) fn react(harness: &mut Harness, action: ReactIntent) -> Vec<Command> {
    harness.intent(Intent::React(action))
}

pub(super) fn changed(text: &str, by: u64, change: ReactionChange, count: u32) -> ServerMessage {
    ServerMessage::ReactionChanged {
        channel_id: channel(ANNONCES),
        message_id: message_id(POST),
        emoji: emoji(text),
        user_id: user(by),
        change,
        count: ReactionCount(count),
    }
}

/// Requests sent, with their purpose.
pub(super) fn requests(commands: &[Command]) -> Vec<(ClientMessage, Purpose)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Request {
                message, purpose, ..
            } => Some((message.clone(), purpose.clone())),
            _ => None,
        })
        .collect()
}

pub(super) fn fetch(text: &str) -> (ClientMessage, Purpose) {
    let message = ClientMessage::FetchReactors {
        message_id: message_id(POST),
        emoji: emoji(text),
    };
    (message, Purpose::Reactors(message_id(POST), emoji(text)))
}

pub(super) fn picker_content(harness: &Harness) -> Option<PickerContent> {
    chat(harness).picker.map(|picker| picker.content)
}

pub(super) fn four() -> Vec<MessageReaction> {
    ["👍", "🎉", "😄", "❤️"]
        .into_iter()
        .map(|text| reaction(text, 1, OwnReaction::None))
        .collect()
}

/// F206: pills in `history` order, mine forward without
/// changing place; a new emoji goes to the end.
#[test]
fn chips_keep_their_order_and_mine_stands_out() {
    let mut harness = harness(
        Role::Member,
        vec![
            reaction("🎉", 2, OwnReaction::None),
            reaction("👍", 1, OwnReaction::Reacted),
        ],
    );
    assert_eq!(
        chips(&harness),
        [("🎉", "2".into(), false), ("👍", "1".into(), true)]
    );
    harness.message(SERVER, changed("😄", BOB, ReactionChange::Added, 1));
    harness.message(SERVER, changed("🎉", ME, ReactionChange::Added, 3));
    assert_eq!(
        chips(&harness),
        [
            ("🎉", "3".into(), true),
            ("👍", "1".into(), true),
            ("😄", "1".into(), false)
        ]
    );
}

/// F207: a click removes my reaction, or adds mine; never refused
/// by the client, even at 5 emojis.
#[test]
fn a_click_on_a_chip_adds_or_removes_mine() {
    let mut list = four();
    list[0].own = OwnReaction::Reacted;
    list.push(reaction("🔥", 2, OwnReaction::None));
    let mut harness = harness(Role::Member, list);
    let removed = react(
        &mut harness,
        ReactIntent::Toggle(message_id(POST), emoji("👍")),
    );
    assert_eq!(
        requests(&removed),
        [(
            ClientMessage::RemoveReaction {
                message_id: message_id(POST),
                emoji: emoji("👍"),
            },
            Purpose::React
        )]
    );
    let added = react(
        &mut harness,
        ReactIntent::Toggle(message_id(POST), emoji("🔥")),
    );
    assert_eq!(
        requests(&added),
        [(
            ClientMessage::AddReaction {
                message_id: message_id(POST),
                emoji: emoji("🔥"),
            },
            Purpose::React
        )]
    );
    let unknown = react(
        &mut harness,
        ReactIntent::Toggle(message_id(POST), emoji("🐶")),
    );
    assert!(requests(&unknown).is_empty(), "no pill");
}

/// F209: the picker opened for a message with 4 emojis shows the grid,
/// announces the limit when the fifth arrives, then the grid comes back
/// when a pill disappears.
#[test]
fn the_picker_announces_the_limit_live() {
    let mut harness = harness(Role::Member, four());
    react(&mut harness, ReactIntent::OpenForMessage(message_id(POST)));
    assert!(matches!(
        picker_content(&harness),
        Some(PickerContent::Grid { .. })
    ));
    harness.message(SERVER, changed("🔥", BOB, ReactionChange::Added, 1));
    assert_eq!(
        picker_content(&harness),
        Some(PickerContent::Limit(LIMIT.into()))
    );
    let entered = react(&mut harness, ReactIntent::PickFirst);
    assert!(requests(&entered).is_empty(), "grid hidden: nothing");
    harness.message(
        SERVER,
        ServerMessage::ReactionCleared {
            channel_id: channel(ANNONCES),
            message_id: message_id(POST),
            emoji: emoji("👍"),
        },
    );
    assert!(matches!(
        picker_content(&harness),
        Some(PickerContent::Grid { .. })
    ));
    let picked = react(&mut harness, ReactIntent::Pick(emoji("🐶")));
    assert_eq!(
        requests(&picked),
        [(
            ClientMessage::AddReaction {
                message_id: message_id(POST),
                emoji: emoji("🐶"),
            },
            Purpose::React
        )]
    );
    assert!(chat(&harness).picker.is_none(), "closed after the choice");
}

/// F209: the server's refusal says the spec's text; another refusal
/// says its reason.
#[test]
fn a_refusal_shows_the_limit_text() {
    let mut harness = harness(Role::Member, four());
    let limit = RequestError::Rejected(ErrorCode::ReactionLimitReached);
    harness.model.request_failed(SERVER, Purpose::React, &limit);
    assert_eq!(harness.view().said(), Some(LIMIT));
    harness
        .model
        .request_failed(SERVER, Purpose::React, &RequestError::NotConnected);
    let notice = harness
        .view()
        .said()
        .map(str::to_owned)
        .expect("refusal explained");
    assert!(notice.starts_with("Réaction refusée : "), "{notice}");
}

/// The draft's picker inserts the emoji at the cursor's place, like
/// a character (F203); Esc closes it without touching the draft.
#[test]
fn the_draft_picker_inserts_at_the_caret() {
    let mut harness = harness(Role::Member, Vec::new());
    assert!(chat(&harness).composer.emoji.is_some(), "bouton emoji");
    harness.intent(Intent::Edit(
        crate::app::intent::Field::Composer,
        "ab".into(),
    ));
    harness.intent(Intent::Caret(crate::app::intent::Field::Composer, 1));
    react(&mut harness, ReactIntent::OpenForDraft);
    assert!(chat(&harness).picker.is_some());
    harness.intent(Intent::Cancel);
    assert!(chat(&harness).picker.is_none());
    assert_eq!(chat(&harness).composer.draft.text, "ab");
    react(&mut harness, ReactIntent::OpenForDraft);
    react(&mut harness, ReactIntent::Pick(emoji("😄")));
    assert_eq!(chat(&harness).composer.draft.text, "a😄b");
    assert!(chat(&harness).picker.is_none());
}

/// F204: `:name` proposes emojis before nicknames; arrows, Enter
/// which replaces the name with the emoji without sending, Esc which closes.
#[test]
fn typing_a_name_completes_an_emoji() {
    use crate::app::intent::Field;
    let mut harness = harness(Role::Member, Vec::new());
    harness.intent(Intent::Edit(Field::Composer, "salut :thumbs".into()));
    let labels = |harness: &Harness| -> Vec<String> {
        let suggestions = chat(harness).composer.suggestions;
        suggestions.into_iter().map(|item| item.label).collect()
    };
    assert_eq!(labels(&harness), ["👍 :thumbsup:", "👎 :thumbsdown:"]);
    harness.intent(Intent::ArrowDown(Field::Composer));
    let commands = harness.intent(Intent::Submit(Field::Composer));
    assert!(
        requests(&commands).is_empty(),
        "Enter validates without sending"
    );
    assert_eq!(chat(&harness).composer.draft.text, "salut 👎");
    harness.intent(Intent::Edit(Field::Composer, "ok :smile".into()));
    assert!(!labels(&harness).is_empty());
    harness.intent(Intent::Cancel);
    assert!(labels(&harness).is_empty());
    assert_eq!(chat(&harness).composer.draft.text, "ok :smile");
}
