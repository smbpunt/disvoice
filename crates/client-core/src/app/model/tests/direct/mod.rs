//! Direct messages between two members (F315 to F326, F378): the
//! section of the server column, the displayed conversation, the counts.

mod blocked_counts;
mod blocked_list;
mod blocking;
mod chat;
mod closed_entry;
mod commands;
mod counts;
mod features;
mod group_edges;
pub(super) mod groups;
mod marks;
mod notifications;
mod pages;
pub(super) mod participants;
mod picker_edges;
mod rights;

use crate::state::Role;
use disvoice_protocol::{
    ChannelId, ClientMessage, Conversation, ConversationCursor, ConversationList, DirectEvent,
    DirectRequest, HistoryState, Participant, RequestId, ServerMessage, Timestamp,
};

use super::{BOB, Harness, ME, welcome};
use crate::app::command::{Asked, Command};
use crate::app::intent::{DirectIntent, Intent};
use crate::app::view::DirectSectionView;
use crate::servers::{ServerEventKind, ServerId};
use crate::state::ServerState;
use crate::state::conversations::fixtures::{direct, participant, said};

pub(super) const SERVER: ServerId = ServerId(1);
/// Conversation with bob.
pub(super) const BOB_PLACE: u64 = 40;

pub(super) fn place(id: u64) -> ChannelId {
    ChannelId::new(id).unwrap()
}

/// Me and `other`, named `nickname`.
fn with(other: u64, nickname: &str) -> (Participant, Participant) {
    (participant(ME, "alice"), participant(other, nickname))
}

/// Conversation with bob, active at `at`, with one unread message of his
/// when `unread`.
pub(super) fn with_bob(at: i64, unread: bool) -> Conversation {
    let last = unread.then(|| said(70, BOB_PLACE, (BOB, "bob"), at));
    direct(BOB_PLACE, with(BOB, "bob"), at, (last, u64::from(unread)))
}

/// `count` conversations with members 100 and up, the newest first.
fn many(count: u64) -> Vec<Conversation> {
    (0..count)
        .map(|n| {
            let other = 100 + n;
            direct(
                1_000 + n,
                with(other, &format!("m{other}")),
                90_000 - n as i64,
                (None, 0),
            )
        })
        .collect()
}

fn page(conversations: Vec<Conversation>, state: HistoryState) -> ServerMessage {
    ServerMessage::Direct(DirectEvent::Conversations {
        request_id: RequestId(1),
        conversations: ConversationList::new(conversations).unwrap(),
        state,
    })
}

/// The `fetch_conversations` asked among `commands`, with its bound.
fn asked_page(commands: &[Command]) -> Option<Option<ConversationCursor>> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            message: ClientMessage::Direct(DirectRequest::FetchConversations { before }),
            asked: Asked::Conversations,
            ..
        } => Some(*before),
        _ => None,
    })
}

/// The answer to `asked`, applied to the state first, as the engine does.
fn answer(harness: &mut Harness, asked: Asked, message: ServerMessage) -> Vec<Command> {
    if let Some(state) = harness.states.servers.get_mut(&SERVER) {
        state.apply(&message);
    }
    let commands = harness
        .model
        .reply_arrived(SERVER, (asked, Ok(message)), &harness.states);
    harness.apply_local(&commands);
    harness.model.sync_bodies(&harness.states);
    commands
}

/// Connected as a member, the first page answered with `conversations`.
pub(super) fn listed(conversations: Vec<Conversation>) -> Harness {
    listed_as(Role::Member, conversations)
}

pub(super) fn listed_as(role: Role, conversations: Vec<Conversation>) -> Harness {
    let mut harness = Harness::new();
    let commands = harness.connect(1, "Chez nous", role);
    assert_eq!(asked_page(&commands), Some(None), "first page asked");
    answer(
        &mut harness,
        Asked::Conversations,
        page(conversations, HistoryState::Complete),
    );
    harness
}

fn section(harness: &Harness) -> DirectSectionView {
    harness.server_view().direct.expect("section shown")
}

fn names(section: &DirectSectionView) -> Vec<String> {
    section.rows.iter().map(|row| row.name.clone()).collect()
}

/// Click on the row of `id`.
pub(super) fn open(harness: &mut Harness, id: u64) -> Vec<Command> {
    harness.intent(Intent::SelectChannel(place(id)))
}

/// F323: before its first page the section says nothing; then "No direct
/// messages.", one row, fifty with "See more", which brings the 51st.
#[test]
fn the_section_lists_none_one_fifty_then_fifty_one() {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    assert_eq!(section(&harness).empty, None, "not read yet");
    answer(
        &mut harness,
        Asked::Conversations,
        page(Vec::new(), HistoryState::Complete),
    );
    let empty = section(&harness);
    assert_eq!(empty.title, "Messages privés");
    assert_eq!(empty.empty.as_deref(), Some("Aucun message privé."));
    assert!(empty.rows.is_empty() && empty.more.is_none());

    let one = section(&listed(vec![with_bob(2_000, false)]));
    assert_eq!(names(&one), ["bob"]);
    assert_eq!(one.empty, None);
    assert_eq!(one.more, None);

    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    answer(
        &mut harness,
        Asked::Conversations,
        page(many(50), HistoryState::More),
    );
    let fifty = section(&harness);
    assert_eq!(fifty.rows.len(), 50);
    let (label, more) = fifty.more.expect("See more");
    assert_eq!(label, "Voir plus");
    assert_eq!(more, Intent::Direct(DirectIntent::More));
    let commands = harness.intent(more);
    let cursor = asked_page(&commands).flatten().expect("next page");
    assert_eq!(cursor.channel_id, place(1_049));
    assert_eq!(cursor.activity_at, Timestamp(90_000 - 49));
    let last = direct(2_000, with(300, "m300"), 10, (None, 0));
    answer(
        &mut harness,
        Asked::Conversations,
        page(vec![last], HistoryState::Complete),
    );
    let all = section(&harness);
    assert_eq!(all.rows.len(), 51);
    assert_eq!(all.rows[50].name, "m300");
    assert_eq!(all.more, None);
}

/// F323: the excerpt of my own last message starts with "Vous : ", not
/// that of the other.
#[test]
fn my_last_message_is_prefixed_with_you() {
    let mine = said(60, BOB_PLACE, (ME, "alice"), 2_000);
    let theirs = said(61, 41, (3, "carl"), 1_000);
    let harness = listed(vec![
        direct(BOB_PLACE, with(BOB, "bob"), 2_000, (Some(mine), 0)),
        direct(41, with(3, "carl"), 1_000, (Some(theirs), 1)),
    ]);
    let rows = section(&harness).rows;
    let text = |index: usize| -> Vec<String> {
        rows[index]
            .excerpt
            .iter()
            .map(|part| part.text.clone())
            .collect()
    };
    assert_eq!(text(0), ["Vous : ", "message 60"]);
    assert_eq!(text(1), ["message 61"]);
}

/// F323: a received message brings its conversation to the top, with
/// its badge.
#[test]
fn a_received_message_sorts_the_list() {
    let carl = direct(41, with(3, "carl"), 1_000, (None, 0));
    let mut harness = listed(vec![with_bob(2_000, false), carl]);
    assert_eq!(names(&section(&harness)), ["bob", "carl"]);
    harness.message(
        SERVER,
        ServerMessage::MessageCreated {
            message: said(80, 41, (3, "carl"), 3_000),
        },
    );
    let rows = section(&harness).rows;
    assert_eq!(rows[0].name, "carl");
    assert_eq!(rows[0].unread.as_deref(), Some("1"));
    assert_eq!(rows[1].unread, None);
}

/// F322: the conversation appears at its first received message, counted
/// once.
#[test]
fn a_conversation_appears_at_its_first_message() {
    let mut harness = listed(Vec::new());
    let first = said(70, BOB_PLACE, (BOB, "bob"), 3_000);
    let conversation = direct(BOB_PLACE, with(BOB, "bob"), 3_000, (Some(first.clone()), 1));
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }),
    );
    let commands = harness.message(SERVER, ServerMessage::MessageCreated { message: first });
    assert_eq!(asked_page(&commands), None, "already listed");
    let rows = section(&harness).rows;
    assert_eq!(names(&section(&harness)), ["bob"]);
    assert_eq!(rows[0].unread.as_deref(), Some("1"));
    assert_eq!(section(&harness).empty, None);
}

/// F323: a click on a row shows the conversation like a channel, titled
/// by the other; unknown identifiers are not shown.
#[test]
fn a_row_shows_its_conversation() {
    let mut harness = listed(vec![with_bob(2_000, true)]);
    open(&mut harness, BOB_PLACE);
    let view = harness.server_view();
    let chat = view.chat().expect("conversation shown");
    assert_eq!(chat.title.text, "bob");
    assert_eq!(chat.kind, crate::app::view::ChatKindView::Direct);
    assert!(view.direct.as_ref().unwrap().rows[0].selected);
    assert_eq!(view.members.title, "Participants · 2");
    open(&mut harness, 999);
    assert_eq!(
        harness.server_view().chat().map(|chat| chat.id),
        Some(place(BOB_PLACE))
    );
}

/// F323: after a reconnection the displayed conversation waits for the
/// first page of my conversations, then is shown again; gone from it,
/// the first channel takes its place.
#[test]
fn a_reconnection_keeps_the_displayed_conversation() {
    let mut harness = listed(vec![with_bob(2_000, false)]);
    open(&mut harness, BOB_PLACE);
    let resync = |harness: &mut Harness| {
        let fresh = ServerState::from_welcome(&welcome("Chez nous", Role::Member));
        harness.states.servers.insert(SERVER, fresh);
        harness.event(SERVER, ServerEventKind::Synchronized)
    };
    let commands = resync(&mut harness);
    assert_eq!(asked_page(&commands), Some(None));
    assert_eq!(harness.model.current(), Some((SERVER, place(BOB_PLACE))));
    answer(
        &mut harness,
        Asked::Conversations,
        page(vec![with_bob(2_000, false)], HistoryState::Complete),
    );
    let view = harness.server_view();
    assert_eq!(view.chat().map(|chat| chat.id), Some(place(BOB_PLACE)));

    resync(&mut harness);
    answer(
        &mut harness,
        Asked::Conversations,
        page(Vec::new(), HistoryState::Complete),
    );
    let shown = harness.server_view().chat().map(|chat| chat.id);
    assert_eq!(shown, Some(place(super::ANNONCES)));
}
