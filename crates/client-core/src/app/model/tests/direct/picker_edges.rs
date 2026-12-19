//! The member picker at its edges (F318, F321): late or failed searches,
//! no result, those already in the group, a tick out of sight.

use disvoice_protocol::{
    ClientMessage, DirectAvailability, DirectEvent, DirectRequest, MemberMatch, MemberMatches,
    Nickname, RequestId, ServerMessage,
};

use super::super::{BOB, Harness, ME, user};
use super::groups::{GROUP, in_group, online, pick, picker, rows};
use super::{SERVER, answer, listed, place};
use crate::app::command::{Asked, Command};
use crate::app::intent::{DirectIntent, Field, Intent};
use crate::servers::RequestError;

/// The ticket of the search `text` typed.
fn search(harness: &mut Harness, text: &str) -> u64 {
    let commands = harness.intent(Intent::Edit(Field::MemberQuery, text.into()));
    commands
        .iter()
        .find_map(|command| match command {
            Command::Ask {
                message: ClientMessage::Direct(DirectRequest::SearchMembers { .. }),
                asked: Asked::Members(ticket),
                ..
            } => Some(*ticket),
            _ => None,
        })
        .expect("search asked")
}

/// The server's answer: these members, who accept direct messages.
fn found(harness: &mut Harness, ticket: u64, members: &[(u64, &str)]) {
    let members: Vec<_> = members
        .iter()
        .map(|(id, nickname)| (*id, *nickname, DirectAvailability::Available))
        .collect();
    found_with(harness, ticket, &members);
}

/// The server's answer: these members, with what I can do.
fn found_with(harness: &mut Harness, ticket: u64, members: &[(u64, &str, DirectAvailability)]) {
    let members = members
        .iter()
        .map(|(id, nickname, direct)| MemberMatch {
            user_id: user(*id),
            nickname: Nickname::new(*nickname).unwrap(),
            avatar: None,
            direct: *direct,
        })
        .collect();
    answer(
        harness,
        Asked::Members(ticket),
        ServerMessage::Direct(DirectEvent::Members {
            request_id: RequestId(2),
            members: MemberMatches::new(members).unwrap(),
        }),
    );
}

fn new_picker() -> Harness {
    let mut harness = listed(Vec::new());
    harness.intent(Intent::Direct(DirectIntent::NewConversation));
    harness
}

/// F321: the answer of an older search, arrived late, is ignored.
#[test]
fn a_late_answer_of_an_older_search_is_ignored() {
    let mut harness = new_picker();
    let first = search(&mut harness, "zo");
    let second = search(&mut harness, "zoe");
    found(&mut harness, second, &[(30, "zoe")]);
    found(&mut harness, first, &[(31, "zora"), (30, "zoe")]);
    assert_eq!(rows(&picker(&harness)), ["zoe"]);
}

/// F321: a search without result says so; a failed search says why.
#[test]
fn no_result_and_a_failed_search_are_said() {
    let mut harness = new_picker();
    let ticket = search(&mut harness, "xyz");
    found(&mut harness, ticket, &[]);
    assert_eq!(
        picker(&harness).empty.as_deref(),
        Some("Aucun membre trouvé.")
    );
    let ticket = search(&mut harness, "xy");
    harness.model.reply_arrived(
        SERVER,
        (Asked::Members(ticket), Err(RequestError::NotConnected)),
        &harness.states,
    );
    let empty = picker(&harness).empty.expect("the failure");
    assert_ne!(empty, "Aucun membre trouvé.");
    assert!(picker(&harness).rows.is_empty());
}

/// F318: "Add" never proposes who is already in the group, nor me.
#[test]
fn the_participants_are_not_proposed_for_add() {
    let mut harness = in_group(ME);
    online(&mut harness, 3, "carl");
    online(&mut harness, 9, "dora");
    harness.intent(Intent::Direct(DirectIntent::AddParticipants(place(GROUP))));
    assert_eq!(rows(&picker(&harness)), ["dora"]);
    let ticket = search(&mut harness, "o");
    found(&mut harness, ticket, &[(BOB, "bob"), (9, "dora")]);
    assert_eq!(rows(&picker(&harness)), ["dora"]);
}

/// F321: a member ticked from a search stays in sight, first, once the
/// search is emptied.
#[test]
fn a_ticked_member_out_of_the_list_stays_first() {
    let mut harness = new_picker();
    let ticket = search(&mut harness, "zo");
    found(&mut harness, ticket, &[(30, "zoe")]);
    pick(&mut harness, 30);
    harness.intent(Intent::Edit(Field::MemberQuery, String::new()));
    let shown = picker(&harness);
    assert_eq!(rows(&shown), ["zoe", "bob"]);
    assert!(shown.rows[0].ticked);
}

/// F332, F339: a member found who refuses direct messages, or is
/// banned, is greyed with the reason and not ticked; one who accepts is.
#[test]
fn a_member_i_cannot_write_to_is_greyed_and_not_ticked() {
    let mut harness = new_picker();
    let ticket = search(&mut harness, "m");
    found_with(
        &mut harness,
        ticket,
        &[
            (30, "mia", DirectAvailability::Refused),
            (31, "max", DirectAvailability::Banned),
            (32, "mo", DirectAvailability::Available),
        ],
    );
    let shown = picker(&harness);
    let why: Vec<_> = shown.rows.iter().map(|row| row.why.as_deref()).collect();
    assert_eq!(
        why,
        [
            Some("mia n'accepte pas les messages privés."),
            Some("Vous ne pouvez plus écrire à max."),
            None
        ]
    );
    assert_eq!(shown.rows[0].action, None);
    assert_eq!(shown.rows[1].action, None);
    assert!(shown.rows[2].action.is_some());
    for id in [30, 31, 32] {
        pick(&mut harness, id);
    }
    let ticked: Vec<_> = picker(&harness)
        .rows
        .iter()
        .filter(|row| row.ticked)
        .map(|row| row.name.clone())
        .collect();
    assert_eq!(ticked, ["mo"]);
}
