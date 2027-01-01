//! The lists against a server that moves (F584): no hole nor duplicate, one
//! request at a time, and the pauses between the readings.

use disvoice_protocol::{ErrorCode, Nickname, OfflineMember, UserId};

use super::fake::{Server, banned, gone};
use super::*;

mod visitors;

/// The lists are read long after the departures.
const TODAY: Timestamp = Timestamp(1_800_000_000_000);

/// The server, and the time.
struct World {
    server: Server,
    lists: MemberLists,
    now: Instant,
    date: Timestamp,
    tickets: u64,
}

impl World {
    /// `count` members gone, the first one last.
    fn new(count: u64) -> Self {
        Self {
            server: Server {
                offline: (1..=count).map(|user| gone(user, 10_000 - user)).collect(),
                bans: Vec::new(),
            },
            lists: MemberLists::default(),
            now: Instant::now(),
            date: TODAY,
            tickets: 0,
        }
    }

    fn at(&self) -> (Instant, Timestamp) {
        (self.now, self.date)
    }

    fn wait(&mut self, by: Duration) {
        self.now += by;
        self.date.0 += i64::try_from(by.as_millis()).unwrap();
    }

    fn send(&mut self) -> Option<(u64, MemberRequest)> {
        let at = self.at();
        self.tickets += 1;
        let ticket = self.tickets;
        self.lists.next(at, || ticket)
    }

    /// One request sent and answered; `false` if there was none.
    fn exchange(&mut self) -> bool {
        let Some((ticket, request)) = self.send() else {
            return false;
        };
        let answer = self.server.reply(&request);
        let at = self.at();
        self.lists.answered(ticket, Ok(answer), at);
        true
    }

    /// Everything that has to be sent now; how many requests.
    fn settle(&mut self) -> usize {
        let mut sent = 0;
        while self.exchange() {
            sent += 1;
            assert!(sent < 100, "never settles");
        }
        sent
    }

    fn users(&self) -> Vec<u64> {
        let lists = self.lists.shown().unwrap();
        let rows = lists.offline.rows().iter();
        rows.map(|row| row.user_id.get()).collect()
    }

    /// What is shown is the start of the list of the server.
    fn assert_exact(&self, rows: usize) {
        let mut known = self.server.offline.clone();
        known.sort_by_key(OfflineMember::cursor);
        known.truncate(rows);
        let known: Vec<u64> = known.iter().map(|row| row.user_id.get()).collect();
        assert_eq!(self.users(), known);
    }

    /// `user` arrives: no longer offline.
    fn arrives(&mut self, user: u64) {
        self.server.offline.retain(|row| row.user_id.get() != user);
        self.lists.moved();
    }

    /// `user` leaves, now: first of the list.
    fn leaves(&mut self, user: u64) {
        self.server.offline.push(gone(user, 20_000 + user));
        self.lists.moved();
    }
}

/// F584: the first pages, then the others one by one, each member once.
#[test]
fn pages_follow_each_other() {
    let mut world = World::new(120);
    assert_eq!(world.settle(), 3);
    world.assert_exact(50);
    assert_eq!(world.lists.shown().unwrap().offline.total(), 120);
    for (rows, more) in [(100, true), (120, false)] {
        world.lists.see_more(MemberList::Offline);
        assert!(world.lists.reads_more(MemberList::Offline));
        assert_eq!(world.settle(), 1);
        world.assert_exact(rows);
        assert_eq!(world.lists.shown().unwrap().offline.more(), more);
    }
    world.lists.see_more(MemberList::Offline);
    assert_eq!(world.settle(), 0);
}

/// F584: someone arrives and someone leaves while "See more" is on its way:
/// nobody twice at once, then the pages shown are exact.
#[test]
fn moves_during_see_more() {
    let mut world = World::new(160);
    world.settle();
    world.lists.see_more(MemberList::Offline);
    let (ticket, request) = world.send().unwrap();
    // One of each page, and one of the first page who came and left again.
    world.arrives(10);
    world.arrives(70);
    world.arrives(20);
    world.leaves(20);
    world.leaves(500);
    assert_eq!(world.send(), None, "one request at a time");
    let answer = world.server.reply(&request);
    let at = world.at();
    world.lists.answered(ticket, Ok(answer), at);
    let mut users = world.users();
    users.sort_unstable();
    users.dedup();
    assert_eq!(users.len(), world.users().len(), "nobody twice");
    // No hole either: whoever is still gone after the first page is there.
    assert!(
        (51..=100)
            .filter(|user| *user != 70)
            .all(|user| users.contains(&user))
    );
    world.wait(PAUSE);
    assert_eq!(world.settle(), 4, "both pages, the visitors and the bans");
    world.assert_exact(100);
}

/// F584: the list moves between two pages of a reading: another one follows,
/// after the pause, and the former rows stay until its end.
#[test]
fn moves_during_a_reading() {
    let mut world = World::new(160);
    world.settle();
    world.lists.see_more(MemberList::Offline);
    world.settle();
    world.wait(PAUSE);
    let before = world.users();
    world.arrives(3);
    assert!(world.exchange(), "the first page");
    assert_eq!(world.users(), before, "replaced as a block");
    world.arrives(4);
    world.leaves(3);
    assert_eq!(world.settle(), 3, "the rest of the same reading");
    assert_eq!(world.settle(), 0, "not before the pause");
    let due = world.lists.due_in(world.now, world.date).unwrap();
    assert_eq!(due, PAUSE);
    world.wait(due);
    assert_eq!(world.settle(), 4);
    world.assert_exact(100);
    assert_eq!(world.settle(), 0);
    assert_eq!(world.lists.due_in(world.now, world.date), None);
}

/// Any number of events during a reading start one more, not one each.
#[test]
fn a_burst_is_one_reading() {
    let mut world = World::new(5);
    world.settle();
    for user in 1..=4 {
        world.arrives(user);
    }
    assert_eq!(world.settle(), 0);
    world.wait(PAUSE);
    assert_eq!(world.settle(), 3);
    world.assert_exact(1);
}

/// 200 ms for each page read, a second at least.
#[test]
fn the_pause_grows_with_the_pages() {
    let mut world = World::new(400);
    world.settle();
    for _ in 0..6 {
        world.lists.see_more(MemberList::Offline);
        world.settle();
    }
    world.wait(PAUSE);
    world.lists.moved();
    assert_eq!(world.settle(), 9, "seven pages, the visitors and the bans");
    let due = |world: &World| world.lists.due_in(world.now, world.date);
    world.lists.moved();
    assert_eq!(due(&world), Some(Duration::from_millis(1_800)));
    world.wait(Duration::from_millis(1_799));
    assert_eq!(world.settle(), 0);
    world.wait(Duration::from_millis(1));
    assert_eq!(world.settle(), 9);
    // One more page does not shorten it.
    world.lists.see_more(MemberList::Offline);
    assert_eq!(world.settle(), 1);
    world.lists.moved();
    assert_eq!(due(&world), Some(Duration::from_millis(1_800)));
}

/// F584: the number is right again once someone of a page not loaded came.
#[test]
fn the_total_follows_a_page_not_loaded() {
    let mut world = World::new(120);
    world.settle();
    world.wait(PAUSE);
    world.arrives(110);
    world.settle();
    world.assert_exact(50);
    assert_eq!(world.lists.shown().unwrap().offline.total(), 119);
}

/// More than fifty bans: they have their pages too.
#[test]
fn bans_have_pages() {
    let mut world = World::new(1);
    let bans = (1..=70).map(|user| banned(user, user, BanExpiry::Permanent));
    world.server.bans = bans.collect();
    world.settle();
    let shown = |world: &World| {
        let bans = &world.lists.shown().unwrap().bans;
        (bans.rows().len(), bans.total(), bans.more())
    };
    assert_eq!(shown(&world), (50, 70, true));
    let first = world.lists.shown().unwrap().bans.rows()[0].member.clone();
    assert_eq!(first.unwrap().user_id.get(), 70, "the last banned first");
    world.lists.see_more(MemberList::Bans);
    assert_eq!(world.settle(), 1);
    assert_eq!(shown(&world), (70, 70, false));
}

/// The last thing typed wins: one request at a time, and the answer to the
/// former search changes nothing.
#[test]
fn a_search_starts_over() {
    let mut world = World::new(120);
    world.settle();
    world.lists.see_more(MemberList::Offline);
    world.settle();
    world.wait(PAUSE);
    let query = |text: &str| MemberQuery::new(text).ok();
    world.lists.search(query("a"));
    let (ticket, request) = world.send().unwrap();
    world.lists.search(query("ab"));
    assert_eq!(world.send(), None);
    let answer = world.server.reply(&request);
    let at = world.at();
    world.lists.answered(ticket, Ok(answer), at);
    assert!(!world.lists.answers_search());
    assert_eq!(world.users().len(), 100, "still the rows of before");
    let due = world.lists.due_in(world.now, world.date).unwrap();
    assert_eq!(due, PAUSE_PER_PAGE, "fast typing waits a little");
    world.wait(due);
    let (_, request) = world.send().unwrap();
    let MemberRequest::FetchOfflineMembers { query, after, .. } = request else {
        panic!("the offline members first: {request:?}");
    };
    assert_eq!((query.unwrap().as_str(), after), ("ab", None));
}

/// The end of a ban shown reads the lists again, once; a server that still
/// gives it is asked again later, not in a loop.
#[test]
fn the_end_of_a_ban_is_read_again() {
    let mut world = World::new(1);
    let until = |seconds: i64| BanExpiry::Until {
        at: Timestamp(TODAY.0 + seconds * 1_000),
    };
    world.server.bans = vec![banned(2, 1, until(600)), banned(3, 1, until(90))];
    world.settle();
    let due = |world: &World| world.lists.due_in(world.now, world.date);
    assert_eq!(due(&world), Some(Duration::from_secs(90)));
    world.wait(Duration::from_secs(89));
    assert_eq!(world.settle(), 0);
    world.wait(Duration::from_secs(1));
    assert_eq!(world.settle(), 3);
    assert_eq!(due(&world), Some(LATE_CLOCK));
    world.wait(LATE_CLOCK);
    world.server.bans.pop();
    assert_eq!(world.settle(), 3);
    assert_eq!(world.lists.shown().unwrap().bans.rows().len(), 1);
    assert_eq!(due(&world), Some(Duration::from_secs(480)));
}

/// A refusal keeps the rows and says why; nothing is asked in a loop.
#[test]
fn a_refusal_is_said_and_tried_again() {
    let mut world = World::new(120);
    world.settle();
    world.lists.see_more(MemberList::Offline);
    let (ticket, _) = world.send().unwrap();
    let refused = RequestError::Rejected(ErrorCode::Internal);
    let at = world.at();
    world.lists.answered(ticket, Err(refused.clone()), at);
    assert_eq!(world.lists.failed(), Some(&refused));
    assert_eq!(world.settle(), 0);
    world.assert_exact(50);
    world.lists.ask();
    world.wait(PAUSE);
    assert_eq!(world.settle(), 4, "the lists, then the page asked for");
    assert_eq!(world.lists.failed(), None);
    world.assert_exact(100);
}

/// A cut says nothing; back, everything shown is read again at once, and an
/// answer of before is ignored.
#[test]
fn a_cut_reads_again() {
    let mut world = World::new(80);
    world.settle();
    world.lists.see_more(MemberList::Offline);
    world.settle();
    world.lists.moved();
    world.wait(PAUSE);
    let (ticket, request) = world.send().unwrap();
    let at = world.at();
    let mut cut = world.lists.clone();
    cut.answered(ticket, Err(RequestError::Interrupted), at);
    assert_eq!(cut.failed(), None);
    assert!(!cut.settled(), "who left meanwhile is not gone");
    world.lists.connected();
    let late = world.server.reply(&request);
    world.lists.answered(ticket, Ok(late), at);
    world.arrives(1);
    assert_eq!(world.settle(), 4);
    world.assert_exact(79);
}

/// A rename shows at once, in the rows and in those being read.
#[test]
fn a_rename_is_corrected_where_it_is() {
    let mut world = World::new(60);
    world.server.bans = vec![banned(2, 1, BanExpiry::Permanent)];
    world.settle();
    world.wait(PAUSE);
    world.lists.moved();
    world.exchange();
    let zoe = Nickname::new("zoé").unwrap();
    world.lists.renamed(UserId::new(2).unwrap(), &zoe);
    let named = |world: &World| {
        let lists = world.lists.shown().unwrap();
        let ban = lists.bans.rows()[0].member.clone().unwrap();
        (lists.offline.rows()[1].nickname.clone(), ban.nickname)
    };
    assert_eq!(named(&world), (zoe.clone(), zoe.clone()));
    world.server.bans.clear();
    world.settle();
    assert_eq!(world.lists.shown().unwrap().offline.rows()[1].nickname, zoe);
}

/// A page read before a rename and received after it does not bring the former
/// nickname back.
#[test]
fn a_page_older_than_a_rename_is_read_again() {
    let mut world = World::new(3);
    let (ticket, request) = world.send().unwrap();
    let old = world.server.reply(&request);
    let zoe = Nickname::new("zoé").unwrap();
    world.server.offline[0].nickname = zoe.clone();
    world.lists.renamed(UserId::new(1).unwrap(), &zoe);
    let at = world.at();
    world.lists.answered(ticket, Ok(old), at);
    world.settle();
    world.wait(PAUSE);
    assert_eq!(world.settle(), 3);
    assert_eq!(world.lists.shown().unwrap().offline.rows()[0].nickname, zoe);
}

/// "See more" of a list while the page of the other is on its way: one after
/// the other, none lost.
#[test]
fn both_lists_may_wait_for_a_page() {
    let mut world = World::new(80);
    let bans = (1..=70).map(|user| banned(user, user, BanExpiry::Permanent));
    world.server.bans = bans.collect();
    world.settle();
    world.lists.see_more(MemberList::Offline);
    world.lists.see_more(MemberList::Bans);
    assert_eq!(world.settle(), 2);
    let shown = world.lists.shown().unwrap();
    assert_eq!(
        (shown.offline.rows().len(), shown.bans.rows().len()),
        (80, 70)
    );
}
