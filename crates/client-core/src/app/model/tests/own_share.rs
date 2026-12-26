//! My own share in the call (F459) and who watches a share (F460), without a
//! network.

use std::time::Duration;

use disvoice_protocol::{Role, ServerMessage, ShareAudio, VideoEvent};

use super::call::salon_item;
use super::share::{A, go_live, in_voice, launcher, started};
use super::share_watch::{CAROLE, share, watch};
use super::storage::advance;
use super::videos::wanted;
use super::webcam::filming;
use super::{BOB, DISCUSSION, Harness, ME, channel, user};
use crate::app::command::ShareCommand;
use crate::app::intent::{Intent, LauncherIntent, VideoIntent};
use crate::app::model::{OwnShare, ShareEvent, WebcamEvent};
use crate::app::view::{MosaicView, ShareItemView, TileView, VideoButton, ViewerFeed};
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};
use crate::media::SendState;

/// Sharing a screen with its sound.
fn sharing(role: Role) -> Harness {
    let mut harness = in_voice(role);
    go_live(&mut harness, ShareAudio::WithAudio);
    harness
}

fn mosaic(harness: &Harness) -> Option<MosaicView> {
    harness.view().mosaic().cloned()
}

fn mine(harness: &Harness) -> Option<TileView> {
    mosaic(harness)?.mine
}

/// Row of the share of `sharer` in the channel list.
fn row(harness: &Harness, sharer: u64) -> ShareItemView {
    let mut shares = salon_item(harness).shares.into_iter();
    shares
        .find(|item| item.video == share(sharer))
        .expect("share in the list")
}

fn watchers(harness: &mut Harness, sharer: u64, watchers: &[u64]) {
    let watchers = watchers.iter().map(|id| user(*id)).collect();
    let user_id = user(sharer);
    let told = VideoEvent::ShareWatchers { user_id, watchers };
    harness.message(A, ServerMessage::Video(told));
}

/// F459: my share takes the place by itself, from here and without its sound;
/// nothing is asked of the server for it.
#[test]
fn my_share_shows_by_itself_without_sound() {
    let harness = sharing(Role::Member);
    let mosaic = mosaic(&harness).expect("my share");
    assert!(mosaic.tiles.is_empty());
    let shape = (mosaic.shape.shares, mosaic.shape.large, mosaic.shape.mine);
    assert_eq!(shape, (0, None, true));
    let mine = mosaic.mine.expect("my tile");
    assert_eq!(mine.viewer.video, share(ME));
    assert_eq!(mine.viewer.feed, ViewerFeed::Own);
    assert_eq!(mine.viewer.title, "Votre écran");
    assert!(mine.viewer.sound.is_none() && mine.click.is_none());
    let buttons: Vec<_> = mine.buttons.iter().map(|button| button.button).collect();
    assert_eq!(buttons, [VideoButton::Hide]);
    assert_eq!(harness.view().tiles_on_screen(), [mine]);
    assert!(wanted(&harness).is_empty());
    assert!(harness.view().share.viewers.is_empty());
    assert!(harness.model.own_share_in_sight(&harness.states));
}

/// F459: beside the others, it does not count: a single share watched is still
/// alone, large, asked in full, and cannot be resized.
#[test]
fn my_share_does_not_count_among_those_watched() {
    let mut harness = sharing(Role::Member);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    watch(&mut harness, BOB);
    let with_mine = wanted(&harness);
    let shown = mosaic(&harness).expect("both");
    assert_eq!((shown.shape.shares, shown.shape.mine), (1, true));
    let [bob] = &shown.tiles[..] else {
        panic!("one watched share");
    };
    assert!(bob.click.is_none(), "nothing to resize");
    assert!(bob.named && shown.mine.expect("mine").named);

    harness.intent(Intent::Video(VideoIntent::ToggleOwnShare));
    assert_eq!(wanted(&harness), with_mine, "the same version, full");
    let shown = mosaic(&harness).expect("Bob alone");
    assert!(shown.mine.is_none() && !shown.shape.mine);
    assert!(!shown.tiles[0].named);
}

/// F459: hidden by its tile, put back from the channel list: the share goes on
/// for the others. The next share starts shown.
#[test]
fn my_share_is_hidden_then_put_back() {
    let mut harness = sharing(Role::Member);
    assert_eq!(row(&harness, ME).own, Some(OwnShare::Shown));
    let hide = mine(&harness).expect("shown").buttons[0].clone();
    assert_eq!(hide.label, "Masquer");
    let hide = Intent::Video(hide.intent.expect("active"));
    assert!(harness.intent(hide).is_empty(), "nothing told, nothing cut");
    assert!(mosaic(&harness).is_none(), "the avatars again");
    assert!(!harness.model.own_share_in_sight(&harness.states));
    assert_eq!(row(&harness, ME).own, Some(OwnShare::Hidden));
    assert!(harness.view().share.sending.expect("goes on").live);
    let back = Intent::Video(VideoIntent::ToggleOwnShare);
    assert!(harness.intent(back.clone()).is_empty());
    assert!(mine(&harness).is_some());

    harness.intent(back);
    let stop = crate::app::intent::ShareIntent::Stop;
    harness.intent(Intent::Share(stop));
    assert!(mosaic(&harness).is_none());
    go_live(&mut harness, ShareAudio::Silent);
    assert!(mine(&harness).is_some());
}

/// The system shows the main window so, and it lasts.
fn main_window(harness: &mut Harness, seen: WindowSeen) {
    let look = WindowLook {
        seen,
        fullscreen: false,
        overlapped: false,
    };
    harness.intent(Intent::Video(VideoIntent::Window(
        WindowOf::Main,
        Some(look),
    )));
    advance(harness, Duration::from_millis(300));
    harness.model.settle_videos(&harness.states);
}

/// Its images are only prepared for a call view one can see.
#[test]
fn my_share_is_only_prepared_in_sight() {
    let mut harness = sharing(Role::Member);
    let seen = |harness: &Harness| harness.model.own_share_in_sight(&harness.states);
    main_window(&mut harness, WindowSeen::Reduced);
    assert!(!seen(&harness));
    main_window(&mut harness, WindowSeen::Visible);
    launcher(&mut harness, LauncherIntent::Change);
    assert!(!seen(&harness) && harness.view().tiles_on_screen().is_empty());
    launcher(&mut harness, LauncherIntent::Close);
    assert!(seen(&harness));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(!seen(&harness));
}

/// F460: the sharer sees how many watch and who, on the tile and in the list,
/// from the first moment; for the shares of others, a member sees nothing.
#[test]
fn the_sharer_sees_who_watches() {
    let mut harness = sharing(Role::Member);
    let seen = |harness: &Harness| {
        let tile = mine(harness).expect("mine").viewer.watchers;
        assert_eq!(tile, row(harness, ME).watchers);
        tile.expect("told to the sharer")
    };
    assert_eq!(seen(&harness), "Aucun spectateur");
    watchers(&mut harness, ME, &[BOB]);
    assert_eq!(seen(&harness), "1 spectateur : bob");
    watchers(&mut harness, ME, &[]);
    assert_eq!(seen(&harness), "Aucun spectateur");

    harness.message(A, started(BOB, ShareAudio::WithAudio));
    watch(&mut harness, BOB);
    assert_eq!(row(&harness, BOB).watchers, None);
    assert_eq!(harness.view().share.viewers[0].watchers, None);
}

/// F460: an admin sees it for every share, watched or not; demoted, no more,
/// except for their own.
#[test]
fn an_admin_sees_who_watches_until_demoted() {
    let mut harness = sharing(Role::Admin);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    harness.message(A, started(CAROLE, ShareAudio::WithAudio));
    watch(&mut harness, BOB);
    watchers(&mut harness, BOB, &[ME]);
    let seen = "1 spectateur : alice";
    assert_eq!(row(&harness, BOB).watchers.as_deref(), Some(seen));
    let header = |harness: &Harness| harness.view().share.viewers[0].watchers.clone();
    assert_eq!(header(&harness).as_deref(), Some(seen));
    let nobody = Some("Aucun spectateur");
    assert_eq!(row(&harness, CAROLE).watchers.as_deref(), nobody);

    let demoted = ServerMessage::RoleChanged {
        user_id: user(ME),
        role: Role::Member,
    };
    harness.message(A, demoted);
    assert_eq!(row(&harness, BOB).watchers, None);
    assert_eq!(header(&harness), None);
    assert_eq!(row(&harness, ME).watchers.as_deref(), nobody);
}

/// F125, F473: a webcam whose images are too heavy for its ceiling is on but
/// seen by nobody: it is said, and no longer once they go out.
#[test]
fn a_webcam_too_large_for_its_cap_is_explained() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    let state = |harness: &mut Harness, state| {
        let event = ShareEvent::Webcam(WebcamEvent::SendState(state));
        let commands = harness.model.share_event(event, &harness.states);
        let commands = super::share::share_commands(&commands);
        assert_eq!(commands, Vec::<ShareCommand>::new());
        harness.view().share.webcam_error
    };
    let error = state(&mut harness, SendState::TooLargeForCap).expect("said");
    assert!(error.contains("(3000 kbit/s)"), "{error}");
    assert_eq!(state(&mut harness, SendState::Sending), None);
    // The next webcam starts without the trouble of this one.
    state(&mut harness, SendState::TooLargeForCap);
    let stop = crate::app::intent::WebcamIntent::Stop;
    super::webcam::act(&mut harness, stop);
    assert_eq!(harness.view().share.webcam_error, None);
    filming(&mut harness);
    assert_eq!(harness.view().share.webcam_error, None);
}
