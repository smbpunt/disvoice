//! Nicknames in the color of their highest role (F617), in the chat and in the
//! list of the members, online or not, and the name of mine under my nickname
//! (X216): what changes is seen without anything being asked again.

use disvoice_protocol::{
    History, HistoryState, RoleColor, RoleId, RoleInfo, RoleKind, RoleList, RoleName, RolesView,
    ServerMessage,
};

use super::direct::groups::{GROUP, in_group};
use super::direct::{SERVER, open};
use super::*;
use crate::app::NamedColor;
use crate::app::command::Command;
use crate::state::role::fixtures::{holding, now_holds, roles, told};

/// Not connected.
const GONE: u64 = 9;
const ADMIN: u64 = 1;
const VISITOR: u64 = 2;
const RAID: u64 = 10;
const FRIEND: u64 = 11;

const RAID_BLUE: (u64, RoleColor) = (RAID, RoleColor::Blue);
const FRIEND_PINK: (u64, RoleColor) = (FRIEND, RoleColor::Pink);

/// The roles of the server: Admin in orange, these, the visitors in green.
fn with(created: &[(u64, RoleColor)]) -> RolesView {
    let mut view = roles(Role::Member);
    let mut list = view.list.as_slice().to_vec();
    for role in &mut list {
        role.color = match role.kind {
            RoleKind::Admin => RoleColor::Orange,
            RoleKind::Visitor | RoleKind::Everyone | RoleKind::Custom => RoleColor::Green,
        };
    }
    let created = created.iter().map(|(id, color)| RoleInfo {
        id: RoleId::new(*id).unwrap(),
        name: RoleName::new(format!("rôle {id}")).unwrap(),
        color: *color,
        kind: RoleKind::Custom,
    });
    list.splice(1..1, created);
    view.list = RoleList::new(list).unwrap();
    view
}

fn said_as(id: u64, author: u64, role: u64) -> ChatMessage {
    let mut said = message(id, DISCUSSION, author);
    said.author_role = RoleId::new(role).unwrap();
    said
}

fn page(messages: Vec<ChatMessage>) -> ServerMessage {
    ServerMessage::History(History {
        channel_id: channel(DISCUSSION),
        messages,
        older: HistoryState::Complete,
        newer: HistoryState::Complete,
        reactions: Vec::new(),
        pins: disvoice_protocol::PinnedMessages::default(),
    })
}

/// Bob, online, is a raider and a friend; so is whoever is gone. Each wrote a
/// message, and so did I, a visitor.
fn chatting() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Repaire", Role::Member);
    harness.message(SERVER, told(with(&[RAID_BLUE, FRIEND_PINK])));
    harness.message(SERVER, now_holds(user(BOB), holding(&[RAID, FRIEND], &[])));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let messages = vec![
        said_as(53, ME, VISITOR),
        said_as(52, GONE, RAID),
        said_as(51, BOB, RAID),
    ];
    harness.message(SERVER, page(messages));
    harness
}

/// Colors of the messages of bob, of whoever is gone and of mine.
fn in_chat(harness: &Harness) -> Vec<Option<NamedColor>> {
    let view = harness.server_view();
    let chat = view.chat().expect("chat");
    chat.messages
        .iter()
        .map(|message| message.author_color)
        .collect()
}

fn in_list(harness: &Harness, id: u64) -> Option<NamedColor> {
    let members = harness.server_view().members.members;
    let member = members.iter().find(|member| member.user == user(id));
    member.expect("listed").color
}

/// Tells something and checks that it asks the server for nothing.
fn tell(harness: &mut Harness, message: ServerMessage) {
    let commands = harness.message(SERVER, message);
    let asks = |command: &Command| {
        matches!(
            command,
            Command::FetchHistory { .. } | Command::Ask { .. } | Command::Request { .. }
        )
    };
    assert!(!commands.iter().any(asks), "{commands:?}");
}

const BLUE: Option<NamedColor> = Some(NamedColor::Blue);
const PINK: Option<NamedColor> = Some(NamedColor::Pink);
const GREEN: Option<NamedColor> = Some(NamedColor::Green);
const YELLOW: Option<NamedColor> = Some(NamedColor::Yellow);

#[test]
fn a_nickname_has_the_color_of_the_highest_role() {
    let harness = chatting();
    assert_eq!(in_chat(&harness), [BLUE, BLUE, GREEN]);
    assert_eq!(in_list(&harness, BOB), BLUE);
    assert_eq!(in_list(&harness, ME), GREEN);
}

#[test]
fn a_role_given_or_taken_changes_the_messages_already_loaded() {
    let mut harness = chatting();
    for id in [BOB, GONE] {
        tell(&mut harness, now_holds(user(id), holding(&[FRIEND], &[])));
    }
    assert_eq!(in_chat(&harness), [PINK, PINK, GREEN]);
    assert_eq!(in_list(&harness, BOB), PINK);
    for id in [BOB, GONE] {
        let admin = holding(&[ADMIN, FRIEND], &[]);
        tell(&mut harness, now_holds(user(id), admin));
    }
    let orange = Some(NamedColor::Orange);
    assert_eq!(in_chat(&harness), [orange, orange, GREEN]);
    assert_eq!(in_list(&harness, BOB), orange);
}

#[test]
fn a_recolored_role_changes_the_messages_already_loaded() {
    let mut harness = chatting();
    let recolored = with(&[(RAID, RoleColor::Yellow), FRIEND_PINK]);
    tell(&mut harness, told(recolored));
    assert_eq!(in_chat(&harness), [YELLOW, YELLOW, GREEN]);
    assert_eq!(in_list(&harness, BOB), YELLOW);
}

/// The server tells the list, then the members whose highest role is another.
#[test]
fn a_moved_role_changes_the_messages_already_loaded() {
    let mut harness = chatting();
    tell(&mut harness, told(with(&[FRIEND_PINK, RAID_BLUE])));
    assert_eq!(in_list(&harness, BOB), PINK, "from the list alone");
    for id in [BOB, GONE] {
        let moved = holding(&[FRIEND, RAID], &[]);
        tell(&mut harness, now_holds(user(id), moved));
    }
    assert_eq!(in_chat(&harness), [PINK, PINK, GREEN]);
    assert_eq!(in_list(&harness, BOB), PINK);
}

#[test]
fn a_deleted_role_leaves_the_next_one_or_the_visitors() {
    let mut harness = chatting();
    tell(&mut harness, told(with(&[FRIEND_PINK])));
    assert_eq!(in_list(&harness, BOB), PINK);
    tell(&mut harness, now_holds(user(BOB), holding(&[FRIEND], &[])));
    tell(
        &mut harness,
        now_holds(user(GONE), holding(&[VISITOR], &[])),
    );
    assert_eq!(in_chat(&harness), [PINK, GREEN, GREEN]);
    tell(&mut harness, told(with(&[])));
    assert_eq!(in_list(&harness, BOB), GREEN, "no role left");
}

/// A page read before a change and received after it, an edited message
/// included: the latest role wins.
#[test]
fn a_message_received_late_shows_the_latest_role() {
    let mut harness = chatting();
    tell(&mut harness, now_holds(user(GONE), holding(&[FRIEND], &[])));
    let late = said_as(54, GONE, RAID);
    harness.message(SERVER, ServerMessage::MessageCreated { message: late });
    let edited = said_as(52, GONE, RAID);
    harness.message(SERVER, ServerMessage::MessageEdited { message: edited });
    assert_eq!(in_chat(&harness), [BLUE, PINK, GREEN, PINK]);

    let mut harness = chatting();
    tell(&mut harness, now_holds(user(GONE), holding(&[FRIEND], &[])));
    let reset = ServerMessage::HistoryReset {
        channel_id: channel(DISCUSSION),
    };
    harness.message(SERVER, reset);
    harness.message(SERVER, page(vec![said_as(52, GONE, RAID)]));
    assert_eq!(in_chat(&harness), [PINK]);
}

/// X216: the name of my highest role, as the server calls it.
#[test]
fn my_highest_role_is_named_under_my_nickname() {
    let mut harness = chatting();
    assert_eq!(harness.server_view().role, "Visiteur");
    tell(
        &mut harness,
        now_holds(user(ME), holding(&[RAID, FRIEND], &[])),
    );
    assert_eq!(harness.server_view().role, "rôle 10");
    assert_eq!(in_list(&harness, ME), BLUE);
    assert_eq!(in_chat(&harness), [BLUE, BLUE, BLUE]);
}

/// The participants of a group who are away: as last told, otherwise no color
/// of a role.
#[test]
fn a_participant_who_is_away_keeps_a_color_once_known() {
    const CARL: u64 = 3;
    let mut harness = in_group(ME);
    open(&mut harness, GROUP);
    harness.message(SERVER, told(with(&[RAID_BLUE])));
    assert_eq!(in_list(&harness, BOB), GREEN);
    assert_eq!(in_list(&harness, CARL), None);
    harness.message(SERVER, now_holds(user(CARL), holding(&[RAID], &[])));
    assert_eq!(in_list(&harness, CARL), BLUE);
    harness.message(
        SERVER,
        ServerMessage::UserDisconnected { user_id: user(BOB) },
    );
    assert_eq!(in_list(&harness, BOB), GREEN, "as when he left");
}

/// The role seen on a message stays known once the message is out of the
/// thread; the one told since wins.
#[test]
fn a_participant_who_is_away_is_known_by_their_messages() {
    const CARL: u64 = 3;
    let mut harness = in_group(ME);
    harness.message(SERVER, told(with(&[RAID_BLUE, FRIEND_PINK])));
    let mut said = said_as(90, CARL, RAID);
    said.channel_id = channel(GROUP);
    harness.message(SERVER, ServerMessage::MessageCreated { message: said });
    assert_eq!(in_list(&harness, CARL), BLUE);
    let reset = ServerMessage::HistoryReset {
        channel_id: channel(GROUP),
    };
    harness.message(SERVER, reset);
    assert_eq!(in_list(&harness, CARL), BLUE);
    harness.message(SERVER, now_holds(user(CARL), holding(&[FRIEND], &[])));
    assert_eq!(in_list(&harness, CARL), PINK);
}
