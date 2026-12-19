use super::*;

fn avatar(id: &str) -> AvatarId {
    AvatarId::new(id).unwrap_or_else(|error| panic!("{error}"))
}

fn on(server: u32, user: u64) -> Member {
    let user = UserId::new(user).unwrap_or_else(|error| panic!("{error}"));
    (ServerId(server), user)
}

fn member(user: u64) -> Member {
    on(1, user)
}

fn bytes(len: usize) -> Arc<[u8]> {
    vec![7; len].into()
}

/// Members `users` of `server`, each with the picture `s{server}p{user}`.
fn pictures(server: u32, users: impl Iterator<Item = u64>) -> Vec<(Member, AvatarId)> {
    users
        .map(|user| (on(server, user), avatar(&format!("s{server}p{user}"))))
        .collect()
}

fn want(photos: &mut Photos, wanted: &[(Member, AvatarId)]) -> Vec<PhotoChange> {
    want_with(photos, wanted, |_| true)
}

fn want_with(
    photos: &mut Photos,
    wanted: &[(Member, AvatarId)],
    open: impl Fn(ServerId) -> bool,
) -> Vec<PhotoChange> {
    let wanted: Vec<(Member, &AvatarId)> = wanted.iter().map(|(m, a)| (*m, a)).collect();
    photos.want(
        &wanted,
        &Pass {
            now: Instant::now(),
            open,
        },
    )
}

fn fetched(changes: &[PhotoChange]) -> Vec<String> {
    changes
        .iter()
        .filter_map(|change| match change {
            PhotoChange::Fetch(_, avatar) => Some(avatar.as_str().to_owned()),
            PhotoChange::Cancel(..) => None,
        })
        .collect()
}

/// The screen stays: every picture asked arrives with `weight` bytes,
/// the next ones are asked, until none is; all those asked, in order.
fn fill(photos: &mut Photos, wanted: &[(Member, AvatarId)], weight: usize) -> Vec<String> {
    let mut asked = Vec::new();
    loop {
        let now = fetched(&want(photos, wanted));
        if now.is_empty() {
            return asked;
        }
        for id in &now {
            let server = wanted
                .iter()
                .find(|(_, a)| a.as_str() == id)
                .map(|((s, _), _)| *s);
            photos.arrived(server.unwrap_or(ServerId(1)), &avatar(id), bytes(weight));
        }
        asked.extend(now);
    }
}

/// Two at a time per server, in the order wanted, the next at each
/// arrival; shown only under the identifier the state gives.
#[test]
fn pictures_come_two_at_a_time_in_order() {
    let mut photos = Photos::default();
    let wanted = pictures(1, 1..=5);
    assert_eq!(fetched(&want(&mut photos, &wanted)), ["s1p1", "s1p2"]);
    assert!(want(&mut photos, &wanted).is_empty());
    assert!(photos.shown(member(1), &avatar("s1p1")).is_none());
    photos.arrived(ServerId(1), &avatar("s1p1"), bytes(10));
    assert!(photos.shown(member(1), &avatar("s1p1")).is_some());
    assert!(photos.shown(member(1), &avatar("z")).is_none());
    assert_eq!(fetched(&want(&mut photos, &wanted)), ["s1p3"]);
}

/// Nothing is asked of a server whose file session is not open.
#[test]
fn nothing_is_asked_without_a_file_session() {
    let mut photos = Photos::default();
    let wanted = pictures(1, 1..=2);
    assert!(want_with(&mut photos, &wanted, |_| false).is_empty());
    assert_eq!(fetched(&want(&mut photos, &wanted)).len(), 2);
}

/// A new identifier: the former picture leaves at once, the new one is
/// fetched; one on its way is cancelled, its late bytes dropped.
#[test]
fn a_new_picture_replaces_the_former() {
    let mut photos = Photos::default();
    let _ = want(&mut photos, &[(member(1), avatar("a"))]);
    photos.arrived(ServerId(1), &avatar("a"), bytes(10));
    let changes = want(&mut photos, &[(member(1), avatar("b"))]);
    assert_eq!(changes, [PhotoChange::Fetch(ServerId(1), avatar("b"))]);
    assert_eq!(photos.kept_bytes(), 0);
    let changes = want(&mut photos, &[(member(1), avatar("c"))]);
    assert_eq!(
        changes,
        [
            PhotoChange::Cancel(ServerId(1), avatar("b")),
            PhotoChange::Fetch(ServerId(1), avatar("c"))
        ]
    );
    photos.arrived(ServerId(1), &avatar("b"), bytes(10));
    assert_eq!(photos.kept_bytes(), 0);
}

/// `avatar_changed` of a member no longer shown drops their picture.
#[test]
fn a_change_drops_the_picture_of_a_member_not_shown() {
    let mut photos = Photos::default();
    let _ = want(&mut photos, &[(member(1), avatar("a"))]);
    photos.arrived(ServerId(1), &avatar("a"), bytes(10));
    let _ = want(&mut photos, &[]);
    assert!(photos.shown(member(1), &avatar("a")).is_some(), "a spare");
    assert!(photos.changed(member(1), Some(&avatar("a"))).is_empty());
    assert!(photos.shown(member(1), &avatar("a")).is_some());
    let _ = photos.changed(member(1), None);
    assert_eq!(photos.len(), 0);
}

/// A lasting failure is not asked for again before the next session.
#[test]
fn a_failed_picture_waits_for_the_next_session() {
    let (mut photos, now) = (Photos::default(), Instant::now());
    let wanted = [(member(1), avatar("a"))];
    let _ = want(&mut photos, &wanted);
    let failed = Outcome::Failed(FetchFailure::Lasting);
    let _ = photos.ended((ServerId(1), &avatar("a")), failed, now);
    assert!(want(&mut photos, &wanted).is_empty());
    let _ = photos.session_began(ServerId(1), |_| None);
    assert_eq!(fetched(&want(&mut photos, &wanted)), ["a"]);
}

/// A passing failure then an arrival: nothing waits any more.
#[test]
fn an_arrival_forgets_the_passing_failure() {
    let (mut photos, now) = (Photos::default(), Instant::now());
    let wanted = [(member(1), avatar("a"))];
    let _ = want(&mut photos, &wanted);
    let busy = Outcome::Failed(FetchFailure::Passing);
    let _ = photos.ended((ServerId(1), &avatar("a")), busy, now);
    assert!(photos.retry_waiting());
    photos.arrived(ServerId(1), &avatar("a"), bytes(10));
    assert!(!photos.retry_waiting());
}

/// A lost session pauses its server until it is open again.
#[test]
fn a_lost_session_asks_nothing_until_resumed() {
    let (mut photos, now) = (Photos::default(), Instant::now());
    let wanted = [(member(1), avatar("a")), (member(2), avatar("b"))];
    let _ = want(&mut photos, &wanted);
    let changes = photos.ended((ServerId(1), &avatar("a")), Outcome::Lost, now);
    assert_eq!(changes, [PhotoChange::Cancel(ServerId(1), avatar("b"))]);
    assert!(want(&mut photos, &wanted).is_empty());
    photos.resumed(ServerId(1));
    assert_eq!(fetched(&want(&mut photos, &wanted)).len(), 2);
}

/// Pictures of 200 KiB: 81 fit the budget, the first wanted; the others
/// are never asked.
#[test]
fn the_pictures_stay_within_their_budget() {
    let mut photos = Photos::default();
    let wanted = pictures(1, 1..=300);
    let asked = fill(&mut photos, &wanted, 200 << 10);
    assert_eq!(asked.len(), BUDGET_BYTES / (200 << 10));
    assert_eq!(asked[0], "s1p1");
    assert!(photos.kept_bytes() <= BUDGET_BYTES);
}

/// Two servers of 64 members, 70 KiB each: going from one to the other
/// and back fetches nothing again.
#[test]
fn going_back_to_a_server_fetches_nothing_again() {
    let mut photos = Photos::default();
    let first = pictures(1, 1..=64);
    let second = pictures(2, 1..=64);
    assert_eq!(fill(&mut photos, &first, 70 << 10).len(), 64);
    assert_eq!(fill(&mut photos, &second, 70 << 10).len(), 64);
    assert!(want(&mut photos, &first).is_empty());
    assert_eq!(photos.kept_bytes(), 128 * (70 << 10));
}

/// When an arrival passes the budget, the pictures shown longest ago
/// leave, the least important of them first; never one on screen.
#[test]
fn spares_leave_least_important_first() {
    let mut photos = Photos::default();
    let first = pictures(1, 1..=50);
    fill(&mut photos, &first, 200 << 10);
    let others = pictures(2, 1..=50);
    fill(&mut photos, &others, 200 << 10);
    assert!(photos.kept_bytes() <= BUDGET_BYTES);
    assert!(photos.shown(on(2, 50), &avatar("s2p50")).is_some());
    assert!(photos.shown(on(1, 50), &avatar("s1p50")).is_none());
    assert!(photos.shown(on(1, 1), &avatar("s1p1")).is_some());
    assert!(want(&mut photos, &others).is_empty());
}

/// Pictures disabled on a server, or hidden: everything leaves, the
/// fetches stop.
#[test]
fn a_server_or_everything_is_forgotten() {
    let mut photos = Photos::default();
    let _ = want(
        &mut photos,
        &[(member(1), avatar("a")), (member(2), avatar("b"))],
    );
    photos.arrived(ServerId(1), &avatar("a"), bytes(10));
    assert_eq!(
        photos.retain_servers(|_| false),
        [PhotoChange::Cancel(ServerId(1), avatar("b"))]
    );
    assert_eq!(photos.len(), 0);
    let _ = want(&mut photos, &[(member(2), avatar("b"))]);
    assert_eq!(
        photos.clear(),
        [PhotoChange::Cancel(ServerId(1), avatar("b"))]
    );
}

/// A new session drops the pictures its members no longer have.
#[test]
fn a_new_session_checks_the_pictures_kept() {
    let mut photos = Photos::default();
    let _ = want(
        &mut photos,
        &[(member(1), avatar("a")), (member(2), avatar("b"))],
    );
    photos.arrived(ServerId(1), &avatar("a"), bytes(10));
    photos.arrived(ServerId(1), &avatar("b"), bytes(10));
    let carol = member(2).1;
    let _ = photos.session_began(ServerId(1), |user| {
        (user == carol).then_some(Some(avatar("b2")))
    });
    assert!(photos.shown(member(1), &avatar("a")).is_some(), "not known");
    assert!(photos.shown(member(2), &avatar("b")).is_none());
}
