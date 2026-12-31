//! What keeps the screen on (F489), without a network: a watched share in
//! sight, and nothing else.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::ShareAudio;

use super::share::{A, go_live, in_voice, started};
use super::share_watch::{CAROLE, share, watch};
use super::videos::{act, done, everything, webcam};
use super::webcam::filming;
use super::{BOB, Harness};
use crate::app::intent::{Intent, VideoIntent};

use crate::servers::ServerEventKind;
use crate::{ConnectionStatus, RetryCause};

fn awake(harness: &Harness) -> bool {
    harness.model.wants_screen_awake(&harness.states)
}

/// Neither my own share nor my own webcam, both in the call view.
#[test]
fn what_i_send_does_not_keep_the_screen_on() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::WithAudio);
    assert!(harness.model.own_share_in_sight(&harness.states));
    assert!(!awake(&harness));
    // Another one, offered but not watched, then watched.
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    assert!(!awake(&harness));
    watch(&mut harness, BOB);
    assert!(awake(&harness));

    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    assert!(harness.model.own_webcam_in_sight(&harness.states));
    assert!(!awake(&harness));
}

/// Nor the webcams of the others, small, large, apart or in fullscreen.
#[test]
fn the_webcams_do_not_keep_the_screen_on() {
    let mut harness = everything();
    let cam = webcam(BOB);
    for action in [
        VideoIntent::Watch(cam),
        VideoIntent::ToggleLarge(cam),
        VideoIntent::OpenWindow(cam),
        VideoIntent::ToggleFullscreen(cam),
    ] {
        done(&mut harness, action);
        assert!(!awake(&harness), "{action:?}");
    }
    done(&mut harness, VideoIntent::Watch(share(CAROLE)));
    assert!(awake(&harness));
}

/// The settings are a page in place of the call; a lost connection leaves
/// nothing to watch.
#[test]
fn the_settings_and_a_lost_connection_let_the_screen_sleep() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    assert!(awake(&harness));
    harness.intent(Intent::OpenSettings);
    assert!(!awake(&harness));
    harness.intent(Intent::Cancel);
    assert!(awake(&harness));
    // Apart, it stays in sight.
    act(&mut harness, VideoIntent::OpenWindow(share(BOB)));
    harness.intent(Intent::OpenSettings);
    assert!(awake(&harness));
    let cut = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    };
    harness.event(A, ServerEventKind::Status(cut));
    assert!(!awake(&harness));
}
