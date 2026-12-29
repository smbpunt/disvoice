//! The small row above the player of who watches a video (F481, F528).

use super::super::call::call;
use super::super::webcams::on;
use super::*;

/// F481, F528: before "Watch" everyone is in the call; watching, only those
/// whose webcam is on, and nothing of what plays.
#[test]
fn who_watches_has_only_the_webcams_above() {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    let before = call(&rig.harness).expect("call view");
    assert_eq!(before.row().count(), before.participants.len());
    assert_eq!(before.row_playing(), before.playing);
    assert!(!before.playing.is_empty() && !before.participants.is_empty());

    let mut rig = Rig::watching(Role::Member);
    let watching = call(&rig.harness).expect("call view");
    assert!(
        watching
            .watch
            .as_ref()
            .is_some_and(|one| one.place.is_some())
    );
    assert_eq!(watching.row().count(), 0);
    assert!(watching.row_playing().is_empty());
    rig.message(on(BOB));
    let filmed = call(&rig.harness).expect("call view");
    let row: Vec<_> = filmed.row().map(|one| one.user).collect();
    assert_eq!(row, [user(BOB)]);
}
