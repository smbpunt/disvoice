//! Who has a role, in its settings (F592): those connected, and the others,
//! read for that role alone, whatever the "Members" tab read.

use std::sync::Arc;

use disvoice_protocol::{
    ChangedMembers, HeldRoles, MEMBER_PAGE_SIZE, MemberFilter, MemberRequest, MemberStanding,
    OfflineMember,
};

use super::super::BOB;
use super::super::admin_member_lists::{Shown as _, due};
use super::super::storage::TestClock;
use super::*;
use crate::app::command::{Asked, Command};
use crate::app::member_lists::fake::{Server, gone};
use crate::app::view::RoleHoldersView;
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind};
use crate::state::Role;
use crate::state::role::fixtures::standing;

const READING: &str = "Lecture des membres hors ligne…";

/// The server says that this member now has this role alone.
fn given(harness: &mut Harness, member: u64, id: u64) -> Vec<Command> {
    let mut standing = standing(Role::Member);
    standing.roles = HeldRoles::new(vec![role(id)]).unwrap();
    let user_id = super::super::user(member);
    let members = ChangedMembers::new(vec![MemberStanding { user_id, standing }]).unwrap();
    let event = RoleEvent::MemberRolesChanged { members };
    harness.message(A, ServerMessage::Roles(event))
}

/// Member `user`, gone at this minute, who has this role alone.
fn away(user: u64, minute: u64, id: u64) -> OfflineMember {
    let mut member = gone(user, minute);
    member.standing.roles = HeldRoles::new(vec![role(id)]).unwrap();
    member
}

/// The page asked for among the effects, if one is.
fn page_asked(commands: &[Command]) -> Option<(u64, MemberRequest)> {
    let mut pages = commands.iter().filter_map(|command| match command {
        Command::Ask {
            server: A,
            message: ClientMessage::Members(request),
            asked: Asked::RoleHolders(ticket),
        } => Some((*ticket, request.clone())),
        _ => None,
    });
    let page = pages.next();
    assert_eq!(pages.count(), 0, "one request at a time");
    page
}

fn answer(
    harness: &mut Harness,
    ticket: u64,
    answer: Result<ServerMessage, RequestError>,
) -> Vec<Command> {
    let states = &harness.states;
    let asked = Asked::RoleHolders(ticket);
    harness.model.reply_arrived(A, (asked, answer), states)
}

/// Answers what is asked, and what comes after each wait, until nothing is;
/// how many pages.
fn read_all(harness: &mut Harness, commands: &[Command], server: &Server) -> usize {
    let mut next = page_asked(commands);
    let mut count = 0;
    while let Some((ticket, request)) = next {
        count += 1;
        let page = Ok(ServerMessage::Members(server.reply(&request)));
        assert_eq!(page_asked(&answer(harness, ticket, page)), None, "paced");
        if harness.model.members_due_in().is_none() {
            return count;
        }
        next = page_asked(&due(harness));
    }
    count
}

/// The "Roles" tab, its clock stopped.
fn stopped() -> Harness {
    let mut harness = tab();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness
}

fn opens(harness: &mut Harness, id: u64) -> Vec<Command> {
    let action = AdminRoleIntent::OpenSettings(role(id));
    harness.intent(Intent::Admin(AdminIntent::Roles(action)))
}

fn holders(harness: &Harness) -> RoleHoldersView {
    view(harness).settings.expect("its settings").holders
}

/// F592: who has the role among those connected; a role given or taken back
/// shows at once. Everybody's role reads nobody.
#[test]
fn the_holders_known_are_listed() {
    let mut harness = stopped();
    let asked = opens(&mut harness, HELPER);
    let reading = |names: &[&str]| RoleHoldersView {
        names: names.iter().map(|name| name.to_string()).collect(),
        note: Some(READING.to_owned()),
    };
    assert_eq!(holders(&harness), reading(&[]));
    given(&mut harness, BOB, HELPER);
    assert_eq!(holders(&harness), reading(&["bob"]));
    read_all(&mut harness, &asked, &Server::default());
    assert_eq!(holders(&harness).note, None);
    given(&mut harness, BOB, MEMBER);
    let none = holders(&harness);
    assert_eq!(none.note.as_deref(), Some("Personne, hors membres bannis."));
    assert!(none.names.is_empty());

    assert_eq!(page_asked(&opens(&mut harness, EVERYONE)), None);
    assert_eq!(holders(&harness).note.as_deref(), Some("Chacun a ce rôle."));
    assert_eq!(harness.model.members_due_in(), None);
}

/// F592: the offline ones are all read, page after page, for this role alone,
/// without the "Members" tab ever open. Connected again, they are listed once.
#[test]
fn the_holders_offline_are_all_read() {
    let helpers = MEMBER_PAGE_SIZE as u64 * 2 + 5;
    let mut offline: Vec<_> = (0..helpers).map(|n| away(100 + n, n, HELPER)).collect();
    offline.push(away(5, 10, MODERATOR));
    let server = Server {
        offline,
        bans: Vec::new(),
    };
    let mut harness = stopped();
    let asked = opens(&mut harness, HELPER);
    let (_, request) = page_asked(&asked).expect("a page");
    assert_eq!(
        request,
        MemberRequest::FetchOfflineMembers {
            query: None,
            filter: MemberFilter::Role {
                role_id: role(HELPER)
            },
            after: None,
        }
    );
    assert_eq!(read_all(&mut harness, &asked, &server), 3);
    let shown = holders(&harness);
    assert_eq!((shown.names.len() as u64, shown.note), (helpers, None));
    harness.arrives(100);
    given(&mut harness, 100, HELPER);
    let names = holders(&harness).names;
    assert_eq!(names.len() as u64, helpers);
    assert_eq!(names.first().map(String::as_str), Some("m100"));

    // Another role starts again; those of the visitors were given none.
    let asked = opens(&mut harness, MODERATOR);
    assert!(holders(&harness).names.is_empty());
    read_all(&mut harness, &asked, &server);
    assert_eq!(holders(&harness).names, ["m5"]);
    let (_, request) = page_asked(&opens(&mut harness, VISITOR)).expect("a page");
    let visitors = matches!(
        request,
        MemberRequest::FetchOfflineMembers {
            filter: MemberFilter::Visitors,
            ..
        }
    );
    assert!(visitors, "{request:?}");
}

/// Whoever leaves, or is given the role while away, is read again after a
/// pause; those at hand stay meanwhile. A name changes in place.
#[test]
fn the_holders_follow_the_server() {
    let mut server = Server {
        offline: vec![away(5, 10, HELPER)],
        bans: Vec::new(),
    };
    let mut harness = stopped();
    let asked = opens(&mut harness, HELPER);
    read_all(&mut harness, &asked, &server);
    server.offline.push(away(6, 20, HELPER));
    let moved = given(&mut harness, 6, HELPER);
    assert_eq!(page_asked(&moved), None, "not at once");
    assert_eq!(holders(&harness).names, ["m5"]);
    let asked = due(&mut harness);
    assert_eq!(holders(&harness).note, None, "those at hand stay");
    read_all(&mut harness, &asked, &server);
    assert_eq!(holders(&harness).names, ["m6", "m5"]);
    given(&mut harness, 5, MEMBER);
    assert_eq!(holders(&harness).names, ["m6"], "at once");
    let renamed = disvoice_protocol::ProfileEvent::NicknameChanged {
        user_id: super::super::user(6),
        nickname: disvoice_protocol::Nickname::new("zoé").unwrap(),
    };
    harness.message(A, ServerMessage::Profile(renamed));
    assert_eq!(holders(&harness).names, ["zoé"]);
}

/// A refusal is said, and read again after a while; a cut link starts
/// again from the first page once back. An answer for another role is ignored.
#[test]
fn a_reading_that_fails_starts_again() {
    let server = Server {
        offline: vec![away(5, 10, HELPER)],
        bans: Vec::new(),
    };
    let mut harness = stopped();
    let (old, request) = page_asked(&opens(&mut harness, MODERATOR)).expect("a page");
    let late = Ok(ServerMessage::Members(server.reply(&request)));
    let (ticket, _) = page_asked(&opens(&mut harness, HELPER)).expect("a page");
    answer(&mut harness, old, late);
    assert_eq!(holders(&harness).note.as_deref(), Some(READING));
    answer(
        &mut harness,
        ticket,
        Err(RequestError::Rejected(ErrorCode::Internal)),
    );
    let note = holders(&harness).note;
    assert_eq!(
        note.as_deref(),
        Some("Les membres hors ligne n'ont pas pu être lus.")
    );
    let wait = harness.model.members_due_in();
    assert_eq!(wait, Some(std::time::Duration::from_secs(10)), "no hurry");
    let asked = due(&mut harness);
    let (ticket, _) = page_asked(&asked).expect("a page");

    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(lost));
    let cut = answer(&mut harness, ticket, Err(RequestError::Interrupted));
    assert_eq!(page_asked(&cut), None, "the server is away");
    assert_eq!(harness.model.members_due_in(), None);
    harness.event(A, ServerEventKind::Status(ConnectionStatus::Connected));
    let back = harness.event(A, ServerEventKind::Synchronized);
    read_all(&mut harness, &back, &server);
    assert_eq!(holders(&harness).names, ["m5"]);
    assert_eq!(holders(&harness).note, None);
}

/// The settings closed, or the tab left, nothing more is asked.
#[test]
fn closed_settings_read_nobody() {
    let close = AdminIntent::Roles(AdminRoleIntent::CloseSettings);
    for leave in [close, AdminIntent::ShowTab(AdminTab::Channels)] {
        let mut harness = stopped();
        opens(&mut harness, HELPER);
        harness.intent(Intent::Admin(leave));
        assert_eq!(page_asked(&harness.changed()), None);
        assert_eq!(harness.model.members_due_in(), None);
    }
}
