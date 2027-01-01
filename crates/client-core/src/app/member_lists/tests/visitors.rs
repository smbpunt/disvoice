//! The list of the visitors gone (F616), and the bans of whoever may not read
//! them (F584).

use crate::state::Role;
use crate::state::role::fixtures::{FRIEND, holding, role_id};

use disvoice_protocol::Standing;

use super::*;

fn visitor(standing: &Standing) -> bool {
    standing.roles.as_slice().contains(&role_id(Role::Member))
}

fn friend() -> Standing {
    holding(&[FRIEND], &[])
}

/// The visitors shown, and their number.
fn visitors(world: &World) -> (Vec<u64>, u64) {
    let lists = world.lists.shown().unwrap();
    let rows = lists.visitors.rows().iter();
    let rows = rows.map(|row| row.user_id.get()).collect();
    (rows, lists.visitors.total())
}

fn ranked(world: &mut World, user: u64, standing: &Standing) {
    let user = UserId::new(user).unwrap();
    world.lists.ranked(user, standing, visitor);
}

/// F616: who is given a role leaves the visitors at once, their number with
/// them; who loses the last one comes back at their place, once.
#[test]
fn a_role_changes_who_is_a_visitor() {
    let mut world = World::new(4);
    world.settle();
    assert_eq!(visitors(&world), (vec![1, 2, 3, 4], 4));
    for _ in 0..2 {
        ranked(&mut world, 2, &friend());
        assert_eq!(visitors(&world), (vec![1, 3, 4], 3));
    }
    assert_eq!(world.users(), [1, 2, 3, 4], "still offline");
    for _ in 0..2 {
        ranked(&mut world, 2, &holding(&[2], &[]));
        assert_eq!(visitors(&world), (vec![1, 2, 3, 4], 4));
    }
}

/// F616: a page read before the change and answered after it does not bring
/// them back.
#[test]
fn a_page_older_than_a_role_is_read_again() {
    let mut world = World::new(3);
    world.settle();
    world.wait(Duration::from_secs(5));
    world.lists.ask();
    let (ticket, request) = world.send().expect("a page");
    let old = world.server.reply(&request);
    world.server.offline[1].standing = friend();
    ranked(&mut world, 2, &friend());
    let at = world.at();
    world.lists.answered(ticket, Ok(old), at);
    world.settle();
    world.wait(Duration::from_secs(5));
    world.settle();
    assert_eq!(visitors(&world), (vec![1, 3], 2));
}

/// F584: the bans are not asked for without the right to read them; gained,
/// they are; lost, nothing is left of them.
#[test]
fn the_bans_are_read_by_whoever_may() {
    let mut world = World::new(1);
    world.server.bans = vec![banned(9, 5, disvoice_protocol::BanExpiry::Permanent)];
    world.lists.reads_bans(BanAccess::Refused);
    assert_eq!(world.settle(), 2, "the members, then the visitors");
    let bans = |world: &World| world.lists.shown().unwrap().bans.rows().len();
    assert_eq!(bans(&world), 0);
    world.lists.reads_bans(BanAccess::Given);
    world.wait(Duration::from_secs(5));
    assert_eq!(world.settle(), 3);
    assert_eq!(bans(&world), 1);
    world.lists.reads_bans(BanAccess::Refused);
    assert_eq!(bans(&world), 0);
    world.wait(Duration::from_secs(5));
    assert_eq!(world.settle(), 2);
    assert_eq!(bans(&world), 0);
}
