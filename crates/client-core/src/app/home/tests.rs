//! Recap, card sorting and choice of the home channel (F151, F153), without
//! network.

use super::{
    Activity, CALM_UNREAD_MAX, MAX_CARDS, Reach, Summary, best_channel, is_calm, most_active,
    summary,
};

fn activity(personal: u64, everyone: u64, unread: u64) -> Activity {
    Activity {
        personal,
        everyone,
        unread,
        direct: 0,
        direct_mentions: 0,
    }
}

#[test]
fn summary_adds_up_connected_servers_only() {
    let servers = [
        Reach::Online(activity(1, 0, 4)),
        Reach::Unreachable,
        Reach::Online(activity(0, 2, 3)),
        Reach::Online(Activity::default()),
        Reach::Unreachable,
    ];
    assert_eq!(
        summary(&servers),
        Summary {
            active_servers: 2,
            total: activity(1, 2, 7),
            unreachable: 2,
        }
    );
    assert!(!is_calm(summary(&servers).total));
}

#[test]
fn unreachable_servers_never_count_in_the_figures() {
    // An offline or connecting server has no figures to give:
    // it counts only in "unreachable".
    let away = summary(&[Reach::Unreachable, Reach::Unreachable]);
    assert_eq!(away.active_servers, 0);
    assert_eq!(away.total, Activity::default());
    assert_eq!(away.unreachable, 2);
    assert!(is_calm(away.total));
}

#[test]
fn everything_at_zero_is_calm() {
    let quiet = summary(&[
        Reach::Online(Activity::default()),
        Reach::Online(Activity::default()),
    ]);
    assert!(is_calm(quiet.total));
    assert_eq!(quiet.unreachable, 0);
    assert!(is_calm(summary(&[]).total));
}

#[test]
fn cards_rank_personal_then_everyone_then_unread() {
    let servers = vec![
        ('a', activity(0, 0, 9)),
        ('b', activity(0, 1, 1)),
        ('c', activity(1, 0, 1)),
        ('d', activity(0, 1, 2)),
        ('e', activity(1, 0, 3)),
    ];
    let order: Vec<char> = most_active(servers).into_iter().map(|(id, _)| id).collect();
    // Personal mentions first (e, c: 3 unreads against 1), then
    // `@all` (d, b: 2 unreads against 1), then unreads (a).
    assert_eq!(order, ['e', 'c', 'd', 'b', 'a']);
}

#[test]
fn full_ties_keep_the_list_order() {
    let servers = vec![
        ('a', activity(1, 1, 2)),
        ('b', activity(2, 0, 2)),
        ('c', activity(1, 1, 2)),
        ('d', activity(1, 1, 2)),
    ];
    let order: Vec<char> = most_active(servers).into_iter().map(|(id, _)| id).collect();
    assert_eq!(order, ['b', 'a', 'c', 'd']);
}

#[test]
fn cards_need_an_unread_message_and_stop_at_five() {
    let mut servers: Vec<(u32, Activity)> = (0..7).map(|id| (id, activity(0, 0, 1))).collect();
    servers.insert(2, (99, Activity::default()));
    let cards = most_active(servers);
    assert_eq!(cards.len(), MAX_CARDS);
    let ids: Vec<u32> = cards.into_iter().map(|(id, _)| id).collect();
    assert_eq!(ids, [0, 1, 2, 3, 4]);
    assert!(most_active(vec![(1, Activity::default())]).is_empty());
}

#[test]
fn best_channel_ranks_like_the_cards() {
    let channels = vec![
        ("général", activity(0, 0, 8)),
        ("jeux", activity(0, 2, 2)),
        ("annonces", activity(0, 2, 5)),
        ("perso", activity(1, 0, 1)),
    ];
    assert_eq!(best_channel(channels), Some("perso"));
    let channels = vec![
        ("général", activity(0, 0, 8)),
        ("jeux", activity(0, 2, 2)),
        ("annonces", activity(0, 2, 5)),
    ];
    assert_eq!(best_channel(channels), Some("annonces"));
    let channels = vec![("général", activity(0, 0, 1)), ("jeux", activity(0, 0, 3))];
    assert_eq!(best_channel(channels), Some("jeux"));
}

#[test]
fn best_channel_ties_go_to_the_first_in_the_list() {
    let channels = vec![
        ("calme", Activity::default()),
        ("un", activity(1, 1, 2)),
        ("deux", activity(1, 1, 2)),
    ];
    assert_eq!(best_channel(channels), Some("un"));
    let quiet = vec![
        ("premier", Activity::default()),
        ("second", Activity::default()),
    ];
    // Nothing left to read: no channel is imposed.
    assert_eq!(best_channel(quiet), None);
    assert_eq!(best_channel::<&str>(Vec::new()), None);
}

/// F171: calm at 10 unreads, no longer at 11; a single mention, personal
/// or `@all`, is enough to leave calm.
#[test]
fn calm_threshold_is_ten_unread_and_no_mention() {
    assert_eq!(CALM_UNREAD_MAX, 10);
    assert!(is_calm(Activity::default()));
    assert!(is_calm(activity(0, 0, 10)));
    assert!(!is_calm(activity(0, 0, 11)));
    assert!(!is_calm(activity(1, 0, 1)));
    assert!(!is_calm(activity(0, 1, 1)));
    assert!(!is_calm(activity(1, 0, 10)));
    assert!(!is_calm(activity(0, 1, 11)));
}
