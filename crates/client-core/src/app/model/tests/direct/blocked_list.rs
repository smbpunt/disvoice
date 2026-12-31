//! My direct messages in the "Profile" tab (F331, F335, F339): the list
//! of my blocked members as the server gives it, « Débloquer », and «
//! Refuser les messages privés » beside the sentence on encryption.

use crate::state::Role;
use disvoice_protocol::{
    BlockedIds, BlockedUser, BlockedUsers, ClientMessage, DirectEvent, DirectPolicy, DirectRequest,
    Nickname, ProfileEvent, RequestId, ServerMessage,
};

use super::super::profile_page::{open, page};
use super::super::{BOB, Harness, user, welcome};
use super::SERVER;
use super::blocking::{answered, chosen};
use crate::app::command::{Asked, Command};
use crate::app::intent::{Intent, ProfileIntent};
use crate::app::view::profile::{BlockedView, DirectPartView};
use crate::servers::ServerEventKind;
use crate::state::{DirectChoice, ServerState};

const CARL: u64 = 3;

/// The ticket of the `fetch_blocked` among `commands`.
fn fetch_blocked(commands: &[Command]) -> Option<u64> {
    commands.iter().find_map(|command| match command {
        Command::Ask {
            message: ClientMessage::Direct(DirectRequest::FetchBlocked),
            asked: Asked::Blocked(ticket),
            ..
        } => Some(*ticket),
        _ => None,
    })
}

/// The server's list: these members, by nickname.
fn blocked_answer(harness: &mut Harness, ticket: u64, members: &[(u64, &str)]) {
    let users = members
        .iter()
        .map(|(id, nickname)| BlockedUser {
            user_id: user(*id),
            nickname: Nickname::new(*nickname).unwrap(),
            avatar: None,
        })
        .collect();
    let answer = ServerMessage::Direct(DirectEvent::BlockedUsers {
        request_id: RequestId(1),
        users: BlockedUsers::new(users).unwrap(),
    });
    harness.model.reply_arrived(
        SERVER,
        (Asked::Blocked(ticket), Ok(answer)),
        &harness.states,
    );
}

fn part(harness: &Harness) -> DirectPartView {
    page(harness)
        .mine
        .and_then(|mine| mine.direct)
        .expect("direct part")
}

/// Names and « Débloquer » of the list.
fn names(harness: &Harness) -> Vec<String> {
    match part(harness).blocked {
        BlockedView::Read { rows, .. } => rows.iter().map(|row| row.name.clone()).collect(),
        other => panic!("list not read: {other:?}"),
    }
}

/// Connected with bob and carl blocked, the tab open on their list.
fn with_two_blocked() -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    let state = harness.states.servers.get_mut(&SERVER).unwrap();
    state.chosen(DirectChoice::Block(user(BOB)));
    state.chosen(DirectChoice::Block(user(CARL)));
    let ticket = fetch_blocked(&open(&mut harness)).expect("fetch_blocked");
    assert_eq!(part(&harness).blocked, BlockedView::Loading);
    blocked_answer(&mut harness, ticket, &[(BOB, "bob"), (CARL, "carl")]);
    harness
}

/// F335: the tab reads my blocked members; « Débloquer » asks the
/// server, and on its `ack` the member leaves the list, read again.
#[test]
fn the_blocked_list_unblocks_on_the_servers_ack() {
    let mut harness = with_two_blocked();
    let shown = part(&harness);
    assert_eq!(shown.blocked_title, "Membres bloqués");
    assert_eq!(names(&harness), ["bob", "carl"]);
    let BlockedView::Read { rows, empty } = shown.blocked else {
        unreachable!("read");
    };
    assert_eq!(empty, None);
    assert_eq!(rows[0].unblock.label, "Débloquer");
    let choice = chosen(&harness.intent(rows[0].unblock.intent.clone())).unwrap();
    assert_eq!(choice, DirectChoice::Unblock(user(BOB)));
    assert_eq!(names(&harness), ["bob", "carl"], "not before the ack");
    let commands = answered(&mut harness, choice, Ok(()));
    assert_eq!(names(&harness), ["carl"]);
    let again = fetch_blocked(&commands).expect("read again");
    blocked_answer(&mut harness, again, &[]);
    let BlockedView::Read { rows, empty } = part(&harness).blocked else {
        unreachable!("read");
    };
    assert!(rows.is_empty());
    assert_eq!(empty.as_deref(), Some("Aucun membre bloqué."));
}

/// F335: a block acknowledged while the tab is open reads the list
/// again; a blocked member renamed shows his new nickname.
#[test]
fn a_block_and_a_rename_show_in_the_list() {
    let mut harness = with_two_blocked();
    let commands = answered(&mut harness, DirectChoice::Block(user(4)), Ok(()));
    let ticket = fetch_blocked(&commands).expect("read again");
    blocked_answer(
        &mut harness,
        ticket,
        &[(BOB, "bob"), (CARL, "carl"), (4, "dan")],
    );
    assert_eq!(names(&harness), ["bob", "carl", "dan"]);
    harness.message(
        SERVER,
        ServerMessage::Profile(ProfileEvent::NicknameChanged {
            user_id: user(CARL),
            nickname: Nickname::new("charles").unwrap(),
        }),
    );
    assert_eq!(names(&harness), ["bob", "charles", "dan"]);
}

/// F339, F331: « Refuser les messages privés », unchecked by default,
/// beside the sentence on encryption; a click asks the server and greys
/// the box until its `ack`, which checks it.
#[test]
fn refusing_direct_messages_is_checked_on_the_servers_ack() {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    open(&mut harness);
    let refuse = part(&harness).refuse;
    assert_eq!(refuse.label, "Refuser les messages privés");
    assert!(!refuse.on);
    assert_eq!(
        refuse.notice,
        "Les messages privés ne sont pas chiffrés de bout en bout : la personne qui héberge le serveur peut les lire sur son disque."
    );
    let commands = harness.intent(refuse.toggle.expect("clickable"));
    let choice = chosen(&commands).expect("set_direct_policy");
    assert_eq!(choice, DirectChoice::Policy(DirectPolicy::Nobody));
    let saving = part(&harness).refuse;
    assert!(!saving.on && saving.toggle.is_none(), "until the ack");
    let twice = harness.intent(Intent::Profile(ProfileIntent::ToggleRefuseDirect));
    assert!(chosen(&twice).is_none(), "one request at a time");
    answered(&mut harness, choice, Ok(()));
    let saved = part(&harness).refuse;
    assert!(saved.on && saved.toggle.is_some());
}

/// F339: the refusal checked is read back from `welcome` after a
/// reconnection.
#[test]
fn the_refusal_is_read_back_after_a_reconnection() {
    let mut harness = Harness::new();
    harness.connect(1, "Chez nous", Role::Member);
    let mut again = welcome("Chez nous", Role::Member);
    again.direct_policy = DirectPolicy::Nobody;
    again.blocked = BlockedIds::new(vec![user(BOB)]).unwrap();
    harness
        .states
        .servers
        .insert(SERVER, ServerState::from_welcome(&again));
    harness.event(SERVER, ServerEventKind::Synchronized);
    open(&mut harness);
    assert!(part(&harness).refuse.on);
    let state = harness.states.servers.get(&SERVER).unwrap();
    assert!(state.blocks(user(BOB)));
}

/// F335: a resynchronization of the server shown reads my blocked
/// members again; so does "Retry" after a failed reading.
#[test]
fn the_blocked_list_is_read_again_on_resync_and_retry() {
    let mut harness = with_two_blocked();
    let commands = harness.event(SERVER, ServerEventKind::Synchronized);
    assert!(fetch_blocked(&commands).is_some(), "resync");
    let ticket = super::super::profile_page::fetch_ticket(&commands, SERVER);
    harness.model.reply_arrived(
        SERVER,
        (
            Asked::MyProfile(ticket),
            Err(crate::servers::RequestError::NotConnected),
        ),
        &harness.states,
    );
    let commands = harness.intent(Intent::Profile(ProfileIntent::RetryProfile));
    assert!(fetch_blocked(&commands).is_some(), "retry");
}
