//! The offline members and the bans (F584), against a real server: who is in
//! which list, in which order, by pages that a moving list does not break,
//! the search, and for the admins alone.

mod common;
mod files_common;
mod last_seen_common;
mod members_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use std::collections::BTreeSet;
use std::time::Instant;

use common::{Client, config_with_admin};
use disvoice_client_core::Role;
use disvoice_protocol::{
    BanDuration, BanExpiry, BanSeconds, ClientMessage, ErrorCode, HistoryState, OfflineCursor,
    Status, Timestamp, UserId,
};
use last_seen_common::{World, at};
use members_common::{
    ask_bans, ask_offline, ban, bans_page, execute, is_members_changed, last_seen, offline_names,
    offline_page, seed_members,
};
use profile_common::{WITH_VOICE, is_voice_joined, join_voice, set_status};

impl World {
    /// A member who came, and left `seconds` later.
    async fn passed(&mut self, nickname: &str, seconds: i64) -> UserId {
        let session = self.enter(&Client::new(), nickname, Status::Online).await;
        let user_id = session.user_id;
        self.clock.advance_seconds(seconds);
        self.close(session).await;
        self.admin.wait_for(is_members_changed).await;
        user_id
    }

    /// Members written in the file while the server runs: it reads who there
    /// is again after the next change of the roles.
    async fn seed(&mut self, count: u32, at: impl Fn(u32) -> Option<i64>) {
        seed_members(self.data.path(), count, at);
        let promoted = common::roles::grant(self.admin.user_id, common::roles::MEMBER);
        self.admin.ask(promoted).await.0.unwrap();
    }

    /// The members of every page after this place, of a list of `total`.
    async fn next_pages(&mut self, mut after: Option<OfflineCursor>, total: u64) -> Vec<UserId> {
        let mut given = Vec::new();
        loop {
            let page = offline_page(&mut self.admin, None, after).await.unwrap();
            assert_eq!(page.total, total);
            given.extend(page.rows.iter().map(|row| row.user_id));
            after = page.rows.last().map(|row| row.cursor());
            if page.state == HistoryState::Complete {
                return given;
            }
        }
    }
}

/// The last one gone first, those without a date last; the role and the date
/// of each; neither the connected nor the requester.
#[tokio::test]
async fn the_last_one_gone_comes_first() {
    let mut world = World::open().await;
    let bob = world.passed("bob", 10).await;
    let carol = world.passed("carol", 10).await;
    let dave = world.passed("dave", 10).await;
    let _erin = world.enter(&Client::new(), "erin", Status::Away).await;
    let forget = format!("UPDATE users SET last_seen_at = NULL WHERE id = {bob}");
    execute(world.data.path(), &forget);
    let promote = common::roles::set_role(carol, Role::Admin);
    world.admin.ask(promote).await.0.unwrap();

    let page = offline_page(&mut world.admin, None, None).await.unwrap();
    let rows = page.rows.iter();
    let rows = rows.map(|m| (m.user_id, Role::of(&m.standing), m.last_seen.map(|at| at.0)));
    let expected = [
        (dave, Role::Member, at(30)),
        (carol, Role::Admin, at(20)),
        (bob, Role::Member, None),
    ];
    assert_eq!(rows.collect::<Vec<_>>(), expected);
    assert_eq!((page.total, page.state), (3, HistoryState::Complete));
    world.stop().await;
}

/// F586: an invisible member is offline, with the date of their passage;
/// not while in voice, where everyone sees them.
#[tokio::test]
async fn an_invisible_member_is_offline_unless_in_voice() {
    let mut world = World::open().await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let bob_id = bob.user_id;
    assert_eq!(last_seen(&mut world.admin, bob_id).await, None);
    world.clock.advance_seconds(10);
    set_status(&mut bob, Status::Invisible).await.0.unwrap();
    world.admin.wait_for(is_members_changed).await;
    assert_eq!(last_seen(&mut world.admin, bob_id).await, Some(at(10)));

    world.clock.advance_seconds(10);
    bob.ask(join_voice(&bob, "salon")).await.0.unwrap();
    world.admin.wait_for(|m| is_voice_joined(m, bob_id)).await;
    assert_eq!(last_seen(&mut world.admin, bob_id).await, None);
    bob.ask(ClientMessage::LeaveVoice).await.0.unwrap();
    world.admin.wait_for(is_members_changed).await;
    assert_eq!(last_seen(&mut world.admin, bob_id).await, Some(at(10)));
    world.stop().await;
}

/// Between two pages, the row of the cursor and others leave the list, and
/// one of the end comes back at its head: nobody who stayed is skipped, and
/// nobody is given twice.
#[tokio::test]
async fn pages_have_neither_hole_nor_double_while_the_list_moves() {
    let mut world = World::open().await;
    let client = Client::new();
    let bob = world.enter(&client, "bob", Status::Online).await;
    let bob_id = bob.user_id;
    world.close(bob).await;
    world.admin.wait_for(is_members_changed).await;
    world
        .seed(130, |n| (n <= 100).then(|| 1_000 - i64::from(n / 3)))
        .await;
    let late = format!("UPDATE users SET last_seen_at = 1 WHERE id = {bob_id}");
    execute(world.data.path(), &late);
    let everyone = BTreeSet::from_iter(world.next_pages(None, 131).await);
    assert_eq!(everyone.len(), 131);

    let first = offline_page(&mut world.admin, None, None).await.unwrap();
    assert_eq!((first.rows.len(), first.state), (50, HistoryState::More));
    let (head, last) = (first.rows[3].user_id, first.rows[49].user_id);
    for gone in [head, last] {
        world.admin.ask(ban(gone)).await.0.unwrap();
    }
    let bob = world.enter(&client, "bob", Status::Online).await;
    world.clock.advance_seconds(5);
    world.close(bob).await;
    world.dated(bob_id, at(5)).await;

    let mut given: Vec<UserId> = first.rows.iter().map(|row| row.user_id).collect();
    let after = first.rows.last().map(|row| row.cursor());
    given.extend(world.next_pages(after, 129).await);
    let once: BTreeSet<UserId> = given.iter().copied().collect();
    assert_eq!(once.len(), given.len(), "given twice");
    let missed: Vec<_> = everyone.difference(&once).collect();
    assert_eq!(missed, [&bob_id], "back at the head, already read");
    let head = offline_page(&mut world.admin, None, None).await.unwrap();
    assert_eq!(head.rows[0].user_id, bob_id);
    world.stop().await;
}

/// The most recent first, by pages; an identity that never came is there by
/// its key; an expired ban is over, and its member offline again.
#[tokio::test]
async fn the_bans_are_listed_from_the_most_recent() {
    let mut world = World::open().await;
    let bob = world.passed("bob", 10).await;
    let hour = BanDuration::Temporary {
        seconds: BanSeconds::new(3_600).unwrap(),
    };
    let banned = ClientMessage::Ban {
        user_id: bob,
        duration: hour,
    };
    world.admin.ask(banned).await.0.unwrap();
    assert!(offline_names(&mut world.admin, None).await.is_empty());
    let mut sql = String::new();
    for n in 1..=60 {
        sql += &format!(
            "INSERT INTO bans (public_key, created_at) VALUES (X'{:064x}', {});",
            n * 7,
            n / 2
        );
    }
    execute(world.data.path(), &sql);

    let first = bans_page(&mut world.admin, None, None).await.unwrap();
    assert_eq!((first.rows.len(), first.total), (50, 61));
    assert_eq!(first.state, HistoryState::More);
    let member = first.rows[0].member.as_ref().unwrap();
    assert_eq!((member.user_id, member.nickname.as_str()), (bob, "bob"));
    let until = BanExpiry::Until {
        at: Timestamp(at(10 + 3_600).unwrap()),
    };
    assert_eq!(first.rows[0].expiry, until);
    assert_eq!(first.rows[1].member, None);
    let after = Some(first.rows[49].cursor());
    let second = bans_page(&mut world.admin, None, after).await.unwrap();
    assert_eq!((second.rows.len(), second.total), (11, 61));
    assert_eq!(second.state, HistoryState::Complete);
    let mut keys: Vec<String> = first.rows.iter().map(|b| b.public_key.to_hex()).collect();
    keys.extend(second.rows.iter().map(|b| b.public_key.to_hex()));
    assert_eq!(keys.iter().collect::<BTreeSet<_>>().len(), 61);

    world.clock.advance_seconds(3_600);
    let first = bans_page(&mut world.admin, None, None).await.unwrap();
    assert_eq!(first.total, 60);
    assert_eq!(offline_names(&mut world.admin, None).await, ["bob"]);
    world.stop().await;
}

/// F321: the nickname by its words or its start; the ban of someone who
/// never came, by the start of its key.
#[tokio::test]
async fn a_search_filters_both_lists() {
    let mut world = World::open().await;
    let _elsa = world.passed("Elsa", 1).await;
    let marc = world.passed("Marc Élie", 1).await;
    let _bob = world.passed("bob", 1).await;
    let hidden = world
        .enter(&Client::new(), "Elvis", Status::Invisible)
        .await;
    let _online = world.enter(&Client::new(), "Elena", Status::Online).await;
    let admin = &mut world.admin;
    assert_eq!(offline_names(admin, Some("e")).await, ["Elvis", "Elsa"]);
    let words = offline_names(admin, Some("ELI")).await;
    assert_eq!(words, ["Marc Élie"]);
    assert!(offline_names(admin, Some("zoé")).await.is_empty());

    admin.ask(ban(marc)).await.0.unwrap();
    let key = "E1".to_owned() + &"00".repeat(31);
    let never = format!("INSERT INTO bans (public_key, created_at) VALUES (X'{key}', 0)");
    execute(world.data.path(), &never);
    let mut found = async |text| {
        let page = bans_page(&mut world.admin, Some(text), None).await.unwrap();
        assert_eq!(page.total, page.rows.len() as u64);
        let who = page.rows.into_iter().map(|ban| ban.member);
        who.map(|m| m.map(|m| m.user_id)).collect::<Vec<_>>()
    };
    assert_eq!(found("élie").await, [Some(marc)]);
    assert_eq!(found("e").await, [None], "the start of the nickname");
    assert_eq!(found("E100").await, [None]);
    assert_eq!(found("bob").await, []);
    drop(hidden);
    world.stop().await;
}

/// A member is refused both lists, a demoted admin too.
#[tokio::test]
async fn a_member_lists_nobody() {
    let mut world = World::open().await;
    let mut bob = world.enter(&Client::new(), "bob", Status::Online).await;
    let role = |role| common::roles::set_role(bob.user_id, role);
    let (promote, demote) = (role(Role::Admin), role(Role::Member));
    for listing in [ask_offline(None, None), ask_bans(Some("x"), None)] {
        let refused = Err(ErrorCode::Forbidden);
        assert_eq!(bob.ask(listing.clone()).await.0, refused);
        world.admin.ask(promote.clone()).await.0.unwrap();
        assert_eq!(bob.ask(listing.clone()).await.0, Ok(()));
        world.admin.ask(demote.clone()).await.0.unwrap();
        assert_eq!(bob.ask(listing).await.0, refused);
    }
    world.stop().await;
}

/// Unlike `search_members`, the lists do not need the direct messages.
#[tokio::test]
async fn the_lists_work_without_direct_messages() {
    let admin_client = Client::new();
    let off = format!("{WITH_VOICE}\n[direct_messages]\nenabled = false\ngroups = false\n");
    let config = config_with_admin(&admin_client, &off);
    let mut world = World::open_with(config, admin_client, tempfile::tempdir().unwrap()).await;
    world.passed("bob", 1).await;
    assert_eq!(offline_names(&mut world.admin, Some("bo")).await, ["bob"]);
    let none = bans_page(&mut world.admin, None, None).await.unwrap();
    assert_eq!((none.total, none.state), (0, HistoryState::Complete));
    world.stop().await;
}

/// Measure: a page among 1,000 identities, on a real server, with and
/// without a search. Ignored: it depends on the load of the machine.
#[tokio::test]
#[ignore = "measure"]
async fn a_page_among_a_thousand_identities_is_quick() {
    let mut world = World::open().await;
    world.seed(1_000, |n| Some(i64::from(n))).await;
    for text in [None, Some("old9"), Some("o")] {
        let mut times = Vec::new();
        for _ in 0..50 {
            let start = Instant::now();
            let page = offline_page(&mut world.admin, text, None).await.unwrap();
            times.push(start.elapsed());
            assert_eq!(page.rows.len(), 50);
            // Under the pace of a session, to measure the page alone.
            tokio::time::sleep(std::time::Duration::from_millis(110)).await;
        }
        times.sort();
        println!("{text:?}: median {:?}, maximum {:?}", times[25], times[49]);
        assert!(times[25].as_millis() < 100, "{times:?}");
    }
    world.stop().await;
}
