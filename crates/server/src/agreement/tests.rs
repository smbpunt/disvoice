//! The identifier of what one agrees to: every channel, role, duration and
//! holder is in it, and nothing that changes without changing the effect.

use disvoice_protocol::ChannelId;

use super::*;
use crate::rights::fixtures::{EVERYONE, MEMBER, id};

fn view(channel: u64, before: &[u64], after: &[u64]) -> ViewChange {
    let roles = |ids: &[u64]| RoleIds::new(ids.iter().copied().map(id).collect()).unwrap();
    ViewChange {
        channel_id: ChannelId::new(channel).unwrap(),
        before: roles(before),
        after: roles(after),
    }
}

fn keep(channel: u64, before: [Retention; 2], after: [Retention; 2]) -> KeepChange {
    let kept = |[keep_files, keep_messages]: [Retention; 2]| Kept {
        keep_files,
        keep_messages,
    };
    KeepChange {
        channel_id: ChannelId::new(channel).unwrap(),
        before: kept(before),
        after: kept(after),
    }
}

fn channels(opened: Vec<ViewChange>, shortened: Vec<KeepChange>) -> Consequences {
    Consequences::Channels { opened, shortened }
}

fn deleted(role: u64, holders: usize, closed: Vec<ViewChange>) -> Consequences {
    Consequences::RoleDeleted {
        role_id: id(role),
        holders,
        closed,
    }
}

const FOREVER: Retention = Retention::Forever;
const MONTH: Retention = Retention::Days30;
const WEEK: Retention = Retention::Days7;

/// F609: two different effects never have the same identifier, so that none is
/// written with the agreement given to another.
#[test]
fn each_difference_gives_another_identifier() {
    let opened = || view(1, &[], &[MEMBER]);
    let shorter = || keep(1, [FOREVER, FOREVER], [WEEK, FOREVER]);
    let all = [
        channels(vec![opened()], vec![]),
        channels(vec![view(2, &[], &[MEMBER])], vec![]),
        channels(vec![view(1, &[MEMBER], &[])], vec![]),
        channels(vec![view(1, &[], &[MEMBER, EVERYONE])], vec![]),
        channels(vec![opened(), view(2, &[], &[MEMBER])], vec![]),
        channels(vec![opened()], vec![shorter()]),
        channels(vec![], vec![shorter()]),
        channels(vec![], vec![keep(2, [FOREVER, FOREVER], [WEEK, FOREVER])]),
        channels(vec![], vec![keep(1, [FOREVER, FOREVER], [FOREVER, WEEK])]),
        channels(vec![], vec![keep(1, [FOREVER, FOREVER], [MONTH, FOREVER])]),
        channels(vec![], vec![keep(1, [MONTH, FOREVER], [WEEK, FOREVER])]),
        deleted(MEMBER, 1, vec![opened()]),
        deleted(MEMBER, 2, vec![opened()]),
        deleted(9, 1, vec![opened()]),
        deleted(MEMBER, 1, vec![view(2, &[], &[MEMBER])]),
    ];
    for (rank, one) in all.iter().enumerate() {
        for other in &all[rank + 1..] {
            assert_ne!(one.id(), other.id(), "{one:?}\n{other:?}");
        }
        assert!(one.clone().agreed(None).is_err());
        assert!(one.clone().agreed(Some(one.id())).is_ok());
        let other = all[(rank + 1) % all.len()].id();
        let refused = one.clone().agreed(Some(other));
        assert_eq!(refused, Err(Unconfirmed(Box::new(one.clone()))));
    }
}

/// The order in which the channels and the roles are shown is not what one
/// agrees to.
#[test]
fn the_order_of_what_is_shown_is_not_in_the_identifier() {
    let (one, two) = (view(1, &[], &[MEMBER]), view(2, &[], &[MEMBER, EVERYONE]));
    let turned = view(2, &[], &[EVERYONE, MEMBER]);
    let first = channels(vec![one.clone(), two], vec![]);
    assert_eq!(first.id(), channels(vec![turned, one], vec![]).id());
}

/// F596, F609: nothing opened, shortened nor closed, nothing is asked, even
/// with an agreement to something else.
#[test]
fn nothing_is_asked_without_effect() {
    for nothing in [channels(vec![], vec![]), deleted(MEMBER, 3, vec![])] {
        assert_eq!(nothing.clone().agreed(None), Ok(()));
        let old = Some(ImpactId::from_bytes([7; 32]));
        assert_eq!(nothing.agreed(old), Ok(()));
    }
}
