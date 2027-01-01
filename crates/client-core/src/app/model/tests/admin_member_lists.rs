//! The three groups of the "Members" tab in the model (F584, F586): who is
//! in which one, what is asked of the server and when, on a clock set by the
//! test. The pages themselves are tested with `member_lists`.

use std::sync::Arc;
use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    Ban, BanExpiry, ClientMessage, MemberEvent, Nickname, OnlineUser, PublicKey, ServerMessage,
    Status, Timestamp,
};

use super::admin::panel;
use super::storage::{A, TestClock, advance};
use super::{BOB, Harness, ME, user, welcome};
use crate::app::command::{Asked, Command};
use crate::app::intent::{
    AdminIntent, AdminMemberIntent, AdminTab, Field, Intent, MemberList, SelectIntent,
};
use crate::app::member_lists::fake::{Server, banned, gone};
use crate::app::view::AdminMemberView;
use crate::servers::{ConnectionStatus, RequestError, RetryCause, ServerEventKind};
use crate::state::ServerState;

/// The minute of the test clock.
pub(super) const NOW: u64 = 1_800_000_000_000 / 60_000;

/// What happens to the members of a test.
pub(super) trait Shown {
    fn leaves(&mut self, id: u64) -> Vec<Command>;
    fn arrives(&mut self, id: u64) -> Vec<Command>;
    fn changed(&mut self) -> Vec<Command>;
}

impl Shown for Harness {
    fn leaves(&mut self, id: u64) -> Vec<Command> {
        self.message(A, ServerMessage::UserDisconnected { user_id: user(id) })
    }

    fn arrives(&mut self, id: u64) -> Vec<Command> {
        let user = OnlineUser {
            user_id: user(id),
            nickname: Nickname::new(format!("m{id}")).unwrap(),
            standing: crate::state::role::fixtures::standing(Role::Member),
            status: Status::Online,
            avatar: None,
        };
        self.message(A, ServerMessage::UserConnected { user })
    }

    fn changed(&mut self) -> Vec<Command> {
        self.message(A, ServerMessage::Members(MemberEvent::MembersChanged))
    }
}

/// The tab of an admin, its lists read on `server`, the clock stopped.
pub(super) fn members_tab(server: &Server) -> Harness {
    let mut harness = Harness::new();
    harness.model.storage.clock = Arc::new(TestClock::stopped());
    harness.connect(1, "Alpha", Role::Admin);
    harness.intent(Intent::Admin(AdminIntent::Open));
    let commands = harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Members)));
    answer_all(&mut harness, commands, server);
    harness
}

/// The page asked for among the effects, if one is.
pub(super) fn asked(commands: &[Command]) -> Option<(u64, disvoice_protocol::MemberRequest)> {
    let mut pages = commands.iter().filter_map(|command| match command {
        Command::Ask {
            message: ClientMessage::Members(request),
            asked: Asked::AdminMembers(ticket),
            ..
        } => Some((*ticket, request.clone())),
        _ => None,
    });
    let page = pages.next();
    assert_eq!(pages.count(), 0, "one request at a time");
    page
}

/// Answers the pages asked for until there are none; how many.
pub(super) fn answer_all(harness: &mut Harness, commands: Vec<Command>, server: &Server) -> usize {
    let mut next = asked(&commands);
    let mut count = 0;
    while let Some((ticket, request)) = next {
        count += 1;
        assert!(count < 100, "never settles");
        let answer = Ok(ServerMessage::Members(server.reply(&request)));
        let asking = Asked::AdminMembers(ticket);
        let states = &harness.states;
        let commands = harness.model.reply_arrived(A, (asking, answer), states);
        let mut sent = commands.iter();
        let request = sent.find(|command| matches!(command, Command::Request { .. }));
        assert!(request.is_none(), "a page changes nothing: {request:?}");
        next = asked(&commands);
    }
    count
}

/// What the wait brings, as the engine does once it is over.
pub(super) fn due(harness: &mut Harness) -> Vec<Command> {
    let wait = harness.model.members_due_in().expect("something to come");
    advance(harness, wait);
    harness.model.settle_member_lists(&harness.states)
}

pub(super) fn row(harness: &Harness, id: u64) -> AdminMemberView {
    let shown = panel(harness).members;
    let found = shown.members().find(|row| row.id == user(id)).cloned();
    found.unwrap_or_else(|| panic!("no row for {id}: {shown:?}"))
}

pub(super) fn ids(rows: &[AdminMemberView]) -> Vec<u64> {
    rows.iter().map(|row| row.id.get()).collect()
}

/// The titles, and the rows of the first two groups.
pub(super) fn groups(harness: &Harness) -> (Vec<String>, Vec<u64>, Vec<u64>) {
    let shown = panel(harness).members;
    let mut titles = vec![shown.online.title.clone(), shown.offline.title.clone()];
    titles.extend(shown.banned.as_ref().map(|group| group.title.clone()));
    (titles, ids(&shown.online.rows), ids(&shown.offline.rows))
}

pub(super) fn search(harness: &mut Harness, text: &str) -> Vec<Command> {
    harness.intent(Intent::Edit(Field::AdminMemberQuery, text.into()))
}

pub(super) fn never_came(byte: u8) -> Ban {
    Ban {
        public_key: PublicKey::from_bytes([byte; 32]),
        member: None,
        banned_at: Timestamp(0),
        expiry: BanExpiry::Permanent,
    }
}

/// F584: three groups with their number, in their order; nobody banned, no
/// group.
#[test]
fn three_groups_with_their_number() {
    let mut server = Server {
        offline: vec![gone(5, 10), gone(6, 20)],
        bans: Vec::new(),
    };
    let harness = members_tab(&server);
    let titles = ["En ligne · 2", "Hors ligne · 2"]
        .map(str::to_owned)
        .to_vec();
    assert_eq!(groups(&harness), (titles, vec![ME, BOB], vec![6, 5]));
    server.bans = vec![never_came(0xab), banned(7, 3, BanExpiry::Permanent)];
    let harness = members_tab(&server);
    assert_eq!(groups(&harness).0[2], "Bannis · 2");
    let bans = panel(&harness).members.banned.unwrap().rows;
    assert_eq!(bans[0].name, "m7", "the last banned first");
    assert_eq!(bans[1].name, "Clé abababababab…");
    assert_eq!(
        (bans[0].card.is_some(), bans[1].card.is_some()),
        (true, false)
    );
    assert_eq!(bans[0].until, "Définitivement");
}

/// F584: before the answer, the group says it is loading, without a number.
#[test]
fn no_number_before_the_answer() {
    let mut harness = members_tab(&Server::default());
    let offline = |harness: &Harness| panel(harness).members.offline;
    let nobody = offline(&harness);
    assert_eq!(nobody.title, "Hors ligne · 0");
    assert_eq!(nobody.note.as_deref(), Some("Aucun membre hors ligne."));
    search(&mut harness, "m");
    assert_eq!(offline(&harness).title, "Hors ligne");
    assert_eq!(offline(&harness).note.as_deref(), Some("Chargement…"));
}

/// F584: who arrives changes group at once, the numbers with them, before any
/// page; the pages are then read again.
#[test]
fn an_arrival_changes_group_at_once() {
    let mut server = Server {
        offline: vec![gone(5, 10), gone(6, 20)],
        bans: vec![banned(7, 3, BanExpiry::Permanent)],
    };
    let mut harness = members_tab(&server);
    harness.arrives(5);
    let (titles, online, offline) = groups(&harness);
    assert_eq!(titles[..2], ["En ligne · 3", "Hors ligne · 1"]);
    assert_eq!((online, offline), (vec![ME, BOB, 5], vec![6]));
    server.offline.remove(0);
    let commands = due(&mut harness);
    assert_eq!(answer_all(&mut harness, commands, &server), 3);
    assert_eq!(groups(&harness).0[1], "Hors ligne · 1");
    // A ban lifted elsewhere, and the member back before the pages.
    harness.arrives(7);
    assert_eq!(groups(&harness).0.len(), 2, "in one group only");
}

/// F584: the number is right once someone of a page not loaded has come.
#[test]
fn the_number_follows_a_page_not_loaded() {
    let mut server = Server {
        offline: (10..130).map(|id| gone(id, id)).collect(),
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    assert_eq!(groups(&harness).0[1], "Hors ligne · 120");
    assert_eq!(groups(&harness).2.len(), 50);
    server.offline.remove(0);
    harness.arrives(10);
    let commands = due(&mut harness);
    answer_all(&mut harness, commands, &server);
    assert_eq!(groups(&harness).0[1], "Hors ligne · 119");
}

/// F584: "See more" adds the next page, and says it is on its way; an arrival
/// and a departure in the meantime make no duplicate.
#[test]
fn see_more_while_the_list_moves() {
    let mut server = Server {
        offline: (10..130).map(|id| gone(id, id)).collect(),
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let more = panel(&harness).members.offline.more.expect("more to see");
    assert_eq!(more.label, "Voir plus");
    let commands = harness.intent(more.intent);
    let waiting = panel(&harness).members.offline;
    assert_eq!(
        (waiting.more, waiting.note.as_deref()),
        (None, Some("Chargement…"))
    );
    assert_eq!(asked(&harness.arrives(129)), None);
    assert_eq!(asked(&harness.leaves(BOB)), None);
    server.offline.retain(|row| row.user_id != user(129));
    server.offline.push(gone(BOB, 500));
    assert_eq!(answer_all(&mut harness, commands, &server), 1);
    let mut shown = groups(&harness).2;
    shown.extend(groups(&harness).1);
    let count = shown.len();
    shown.sort_unstable();
    shown.dedup();
    assert_eq!(shown.len(), count, "nobody twice");
    let commands = due(&mut harness);
    assert_eq!(answer_all(&mut harness, commands, &server), 4);
    let (titles, _, offline) = groups(&harness);
    assert_eq!(titles[1], "Hors ligne · 120");
    let expected: Vec<u64> = std::iter::once(BOB).chain((30..129).rev()).collect();
    assert_eq!(offline, expected);
}

/// Another tab asks for nothing; back on this one, what moved is read.
#[test]
fn nothing_is_asked_from_another_tab() {
    let mut server = Server::default();
    let mut harness = members_tab(&server);
    let show = |tab| Intent::Admin(AdminIntent::ShowTab(tab));
    harness.intent(show(AdminTab::Channels));
    server.offline.push(gone(5, 10));
    assert_eq!(asked(&harness.changed()), None);
    assert_eq!(harness.model.members_due_in(), None);
    advance(&mut harness, Duration::from_secs(5));
    let commands = harness.intent(show(AdminTab::Members));
    assert_eq!(answer_all(&mut harness, commands, &server), 3);
    assert_eq!(groups(&harness).2, [5]);
}

/// F579: during a cut the lists stay and nothing is asked; back, they are
/// read again at once.
#[test]
fn the_lists_wait_for_the_server() {
    let mut server = Server {
        offline: vec![gone(5, 10)],
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(lost));
    assert_eq!(harness.model.members_due_in(), None);
    assert_eq!(asked(&search(&mut harness, "")), None);
    assert_eq!(groups(&harness).2, [5]);
    server.offline.push(gone(6, 20));
    let state = ServerState::from_welcome(&welcome("Alpha", Role::Admin));
    harness.states.servers.insert(A, state);
    let mut commands = harness.event(A, ServerEventKind::Synchronized);
    let connected = ServerEventKind::Status(ConnectionStatus::Connected);
    commands.extend(harness.event(A, connected));
    assert_eq!(answer_all(&mut harness, commands, &server), 3);
    assert_eq!(groups(&harness).2, [6, 5]);
}

/// A page refused is said, with a way to ask again.
#[test]
fn a_refused_page_is_said() {
    let server = Server {
        offline: (10..130).map(|id| gone(id, id)).collect(),
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let more = AdminMemberIntent::SeeMore(MemberList::Offline);
    let commands = harness.intent(Intent::Admin(AdminIntent::Members(more)));
    let (ticket, _) = asked(&commands).expect("a page");
    let error = RequestError::Rejected(disvoice_protocol::ErrorCode::Internal);
    let asking = Asked::AdminMembers(ticket);
    let states = &harness.states;
    let next = harness.model.reply_arrived(A, (asking, Err(error)), states);
    assert_eq!(asked(&next), None);
    let (why, retry) = panel(&harness).members.failed.expect("said");
    assert!(why.starts_with("Liste des membres : "), "{why}");
    assert_eq!(groups(&harness).2.len(), 50);
    advance(&mut harness, Duration::from_secs(1));
    let commands = harness.intent(retry.intent);
    assert_eq!(answer_all(&mut harness, commands, &server), 4);
    assert_eq!(panel(&harness).members.failed, None);
    assert_eq!(groups(&harness).2.len(), 100);
}

/// The dropdown of someone who has no row any more closes: Enter would act on
/// what is not on screen.
#[test]
fn the_dropdown_leaves_with_its_row() {
    let mut server = Server {
        offline: vec![gone(5, 10)],
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let add = row(&harness, 5).add.expect("roles to give");
    harness.intent(add.opening().unwrap());
    assert!(harness.view().open_select.is_some());
    server.offline.clear();
    advance(&mut harness, Duration::from_secs(1));
    let commands = harness.changed();
    answer_all(&mut harness, commands, &server);
    assert_eq!(harness.view().open_select, None);
    let commands = harness.intent(Intent::Select(SelectIntent::Confirm));
    assert!(commands.is_empty(), "{commands:?}");
}

/// F584: after a refusal "See more" is not offered, a press on the one drawn
/// just before sends nothing; "Retry" brings the page, and the button for the
/// next one.
#[test]
fn see_more_waits_for_retry_after_a_refusal() {
    let server = Server {
        offline: (10..190).map(|id| gone(id, id)).collect(),
        bans: Vec::new(),
    };
    let mut harness = members_tab(&server);
    let offline = |harness: &Harness| panel(harness).members.offline;
    let press = offline(&harness).more.expect("more to see").intent;
    let commands = harness.intent(press.clone());
    let (ticket, _) = asked(&commands).expect("a page");
    let refused = RequestError::Rejected(disvoice_protocol::ErrorCode::Internal);
    let answer = (Asked::AdminMembers(ticket), Err(refused));
    harness.model.reply_arrived(A, answer, &harness.states);
    let shown = offline(&harness);
    assert_eq!((shown.more, shown.note), (None, None));
    assert_eq!(asked(&harness.intent(press.clone())), None);
    advance(&mut harness, Duration::from_secs(1));
    let retry = panel(&harness).members.failed.expect("said").1.intent;
    let commands = harness.intent(retry);
    answer_all(&mut harness, commands, &server);
    assert_eq!(offline(&harness).rows.len(), 100);
    assert_eq!(offline(&harness).more.expect("still more").intent, press);
}
