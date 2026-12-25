//! Several videos watched together (F461 to F463, F467), without a
//! network: what the clicks and the screen displayed ask of the server and of
//! the chain.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareAudio, ShareStopReason, VideoEvent,
    VideoKind, VideoRequest, ViewAudio, ViewVersion,
};

use super::call::call;
use super::share::{A, in_voice, share_commands, share_request, started};
use super::share_watch::{CAROLE, accept_lists, share, two_shares, watch, watch_answer};
use super::storage::TestClock;
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, open_card, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, Slider, VideoIntent};
use crate::app::model::ShareEvent;
use crate::app::video_plan::DrawnSize;
use crate::audio::{HeardShares, UserVolume};
use crate::i18n::ShareLabel;
use crate::media::VideoId;
use crate::servers::RequestError;

pub(super) const DAVE: u64 = 4;
pub(super) const FULL: ViewVersion = ViewVersion::Full;
pub(super) const LIGHT: ViewVersion = ViewVersion::Light;
pub(super) const PAUSED: ViewVersion = ViewVersion::Paused;
pub(super) const ON: ViewAudio = ViewAudio::On;
pub(super) const OFF: ViewAudio = ViewAudio::Off;

pub(super) fn webcam(id: u64) -> VideoId {
    VideoId {
        kind: VideoKind::Webcam,
        ..share(id)
    }
}

/// Bob, Carole and Dave share, in that order; Bob and Carole film themselves,
/// their webcams hidden until they are asked for.
pub(super) fn everything() -> Harness {
    let mut harness = two_shares();
    harness.model.storage.clock = std::sync::Arc::new(TestClock::stopped());
    harness.message(A, started(DAVE, ShareAudio::WithAudio));
    act(&mut harness, VideoIntent::HideWebcams);
    for id in [BOB, CAROLE] {
        let started = VideoEvent::WebcamStarted {
            user_id: user(id),
            channel_id: channel(SALON),
        };
        harness.message(A, ServerMessage::Video(started));
    }
    harness
}

pub(super) fn act(harness: &mut Harness, action: VideoIntent) -> Vec<Command> {
    harness.intent(Intent::Video(action))
}

/// Same, then the server accepts what is asked of it.
pub(super) fn done(harness: &mut Harness, action: VideoIntent) {
    act(harness, action);
    accept_lists(harness);
}

pub(super) type Asked = Vec<(VideoId, ViewVersion, ViewAudio)>;

/// What is wanted of each video, by slot.
pub(super) fn wanted(harness: &Harness) -> Asked {
    let views = harness.model.share.views.wanted().as_slice().iter();
    views
        .map(|view| (VideoId::of(view), view.version, view.audio))
        .collect()
}

/// The list these effects send, if they send one.
pub(super) fn sent(commands: &[Command]) -> Option<Asked> {
    let (message, _) = share_request(commands)?;
    let ClientMessage::Video(VideoRequest::SetVideoViews { views }) = message else {
        panic!("list of views expected: {message:?}");
    };
    let views = views.as_slice().iter();
    Some(
        views
            .map(|view| (VideoId::of(view), view.version, view.audio))
            .collect(),
    )
}

/// Videos that these effects say are drawn nowhere, if they say it.
fn hidden(commands: &[Command]) -> Option<Vec<VideoId>> {
    share_commands(commands)
        .into_iter()
        .find_map(|command| match command {
            ShareCommand::Hide(videos) => Some(videos),
            _ => None,
        })
}

fn stopped(id: u64) -> ServerMessage {
    ServerMessage::ShareStopped {
        user_id: user(id),
        channel_id: channel(SALON),
        reason: ShareStopReason::Stopped,
    }
}

/// F461, F463, F468: alone, full with its sound; then each one added is
/// silent, and all are light in the grid.
#[test]
fn one_two_then_three_shares() {
    let mut harness = everything();
    let commands = act(&mut harness, VideoIntent::Watch(share(CAROLE)));
    assert_eq!(sent(&commands), Some(vec![(share(CAROLE), FULL, ON)]));
    accept_lists(&mut harness);
    let commands = act(&mut harness, VideoIntent::Watch(share(BOB)));
    let two = vec![(share(CAROLE), LIGHT, ON), (share(BOB), LIGHT, OFF)];
    assert_eq!(sent(&commands), Some(two));
    accept_lists(&mut harness);
    done(&mut harness, VideoIntent::Watch(share(DAVE)));
    let three = [
        (share(CAROLE), LIGHT, ON),
        (share(BOB), LIGHT, OFF),
        (share(DAVE), LIGHT, OFF),
    ];
    assert_eq!(wanted(&harness), three);
    // F462: one large, the others small.
    done(&mut harness, VideoIntent::ToggleLarge(share(BOB)));
    let versions: Vec<_> = wanted(&harness).iter().map(|asked| asked.1).collect();
    assert_eq!(versions, [LIGHT, FULL, LIGHT]);
    let large: Vec<_> = harness
        .view()
        .share
        .viewers
        .iter()
        .map(|viewer| viewer.large)
        .collect();
    assert_eq!(large, [false, true, false]);
}

/// F461, F463: "Watch all" takes the shares in progress in the order they
/// were announced, the oldest one alone with its sound; not mine, and not
/// those that come later.
#[test]
fn watch_all_gives_the_sound_to_the_oldest() {
    let mut harness = everything();
    harness.message(A, started(ME, ShareAudio::WithAudio));
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let commands = act(&mut harness, VideoIntent::WatchAll);
    let all = vec![
        (share(BOB), LIGHT, ON),
        (share(CAROLE), LIGHT, OFF),
        (share(DAVE), LIGHT, OFF),
    ];
    assert_eq!(sent(&commands), Some(all));
    assert!(call(&harness).is_some(), "the call view comes on screen");
    assert_eq!(harness.view().share.viewers.len(), 3);

    // One was already watched: it keeps the only sound.
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(DAVE)));
    done(&mut harness, VideoIntent::WatchAll);
    let sounds: Vec<_> = wanted(&harness)
        .into_iter()
        .map(|(video, _, audio)| (video, audio))
        .collect();
    let expected = [(share(DAVE), ON), (share(BOB), OFF), (share(CAROLE), OFF)];
    assert_eq!(sounds, expected);
    let commands = act(&mut harness, VideoIntent::WatchAll);
    assert_eq!(sent(&commands), None, "nothing more to watch");
}

/// F463: sound and volume of each share apart, up to the audio chain; the
/// next one starts at the last volume set.
#[test]
fn each_share_has_its_sound_and_its_volume() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    done(&mut harness, VideoIntent::Watch(share(CAROLE)));
    done(&mut harness, VideoIntent::ToggleSound(share(CAROLE)));
    harness.click(Slider::ShareVolume(user(CAROLE)), 250);
    let at = |id, percent| (user(id), UserVolume::from_percent(percent).unwrap());
    let heard = |harness: &Harness| {
        let plan = harness.model.audio_plan(&harness.states);
        plan.expect("in voice").shares
    };
    let both = HeardShares::new([at(BOB, 100), at(CAROLE, 50)]);
    assert_eq!(heard(&harness), both);
    done(&mut harness, VideoIntent::ToggleSound(share(BOB)));
    assert_eq!(heard(&harness), HeardShares::new([at(CAROLE, 50)]));
    let viewers = harness.view().share.viewers;
    let sound = |index: usize| viewers[index].sound.clone().expect("sound");
    assert_eq!((sound(0).on, sound(0).volume.permille), (false, 500));
    assert_eq!((sound(1).on, sound(1).volume.permille), (true, 250));
    done(&mut harness, VideoIntent::Watch(share(DAVE)));
    done(&mut harness, VideoIntent::ToggleSound(share(DAVE)));
    let both = HeardShares::new([at(CAROLE, 50), at(DAVE, 50)]);
    assert_eq!(heard(&harness), both);
}

/// F461: one share stops, or is taken away: the others go on, no sound turns
/// on by itself; the one left alone becomes full.
#[test]
fn a_share_that_stops_leaves_the_others() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::WatchAll);
    harness.message(A, stopped(BOB));
    let left = [(share(CAROLE), LIGHT, OFF), (share(DAVE), LIGHT, OFF)];
    assert_eq!(wanted(&harness), left);
    assert_eq!(harness.view().notice, None);
    accept_lists(&mut harness);
    let commands = act(&mut harness, VideoIntent::StopWatching(share(CAROLE)));
    assert_eq!(sent(&commands), Some(vec![(share(DAVE), FULL, OFF)]));
}

/// X2: "Watch" on a share that has just stopped, known already or learned
/// during the wait: the click is answered, and nothing stays awaited.
#[test]
fn a_share_that_stops_under_the_click_is_said() {
    let ended = Some("Impossible de regarder ce partage : ce partage s'est arrêté");
    let mut harness = everything();
    harness.message(A, stopped(BOB));
    let commands = act(&mut harness, VideoIntent::Watch(share(BOB)));
    assert!(commands.is_empty(), "{commands:?}");
    assert_eq!(harness.view().notice.as_deref(), ended);
    assert!(harness.view().share.viewers.is_empty());

    let mut harness = everything();
    act(&mut harness, VideoIntent::Watch(share(BOB)));
    let commands = harness.message(A, stopped(BOB));
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    assert_eq!(harness.view().notice.as_deref(), ended);
    // Accepted or not, the server is told that nothing is watched.
    let commands = watch_answer(&mut harness, &[BOB], Ok(()));
    assert_eq!(sent(&commands), Some(Vec::new()));
    assert!(harness.view().share.viewers.is_empty());

    // Once it was shown, its end needs no word.
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    harness.message(A, stopped(BOB));
    assert_eq!(harness.view().notice, None);

    // Not even while it was coming back on a new session.
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    let lost = ShareEvent::SessionLost;
    harness.model.share_event(lost, &harness.states);
    assert!(harness.view().share.viewers[0].waiting);
    harness.message(A, stopped(BOB));
    assert!(harness.view().share.viewers.is_empty());
    assert_eq!(harness.view().notice, None);
}

/// Taken away then watched again during the wait: the answer to the first
/// list is not the one awaited.
#[test]
fn watched_again_during_the_wait_is_still_awaited() {
    let mut harness = everything();
    for action in [
        VideoIntent::Watch(share(BOB)),
        VideoIntent::StopWatching(share(BOB)),
        VideoIntent::Watch(share(BOB)),
    ] {
        act(&mut harness, action);
    }
    watch_answer(&mut harness, &[BOB], Ok(()));
    assert!(harness.view().share.viewers[0].waiting);
    watch_answer(&mut harness, &[BOB], Ok(()));
    assert!(!harness.view().share.viewers[0].waiting);
}

/// F467: a chat opened, then closed: the share goes on, light, with its sound,
/// the webcam is paused; everything comes back with the call view.
#[test]
fn a_chat_opened_then_closed() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    done(&mut harness, VideoIntent::Watch(webcam(CAROLE)));
    let shown = [(share(BOB), FULL, ON), (webcam(CAROLE), LIGHT, OFF)];
    assert_eq!(wanted(&harness), shown);
    let commands = harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    let away = vec![(share(BOB), LIGHT, ON), (webcam(CAROLE), PAUSED, OFF)];
    assert_eq!(sent(&commands), Some(away.clone()));
    let videos = vec![share(BOB), webcam(CAROLE)];
    assert_eq!(hidden(&commands), Some(videos));
    accept_lists(&mut harness);
    let commands = harness.intent(Intent::OpenCall);
    assert_eq!(sent(&commands), Some(shown.to_vec()));
    assert_eq!(hidden(&commands), Some(Vec::new()));
    accept_lists(&mut harness);
    // The settings are a page: the call view is no longer there.
    harness.intent(Intent::OpenSettings);
    assert_eq!(wanted(&harness), away);
    accept_lists(&mut harness);
    harness.intent(Intent::Cancel);
    assert_eq!(wanted(&harness), shown);
}

/// F467: the small windows over the call view change nothing.
#[test]
fn a_small_window_over_the_call_changes_nothing() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    for open in [
        open_card(BOB),
        Intent::OpenAddServer,
        Intent::RemoveServer(A),
    ] {
        for intent in [open, Intent::Cancel] {
            let commands = harness.intent(intent);
            assert!(share_commands(&commands).is_empty(), "{commands:?}");
            assert_eq!(sent(&commands), None);
        }
    }
}

/// A refusal of the server takes away the video just asked for; a decoder that
/// fails, its video alone. What is said names a share: nothing for a webcam.
#[test]
fn a_failure_takes_one_video_away() {
    let mut harness = everything();
    done(&mut harness, VideoIntent::Watch(share(BOB)));
    act(&mut harness, VideoIntent::Watch(share(CAROLE)));
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    watch_answer(&mut harness, &[BOB, CAROLE], refused);
    assert_eq!(wanted(&harness), [(share(BOB), FULL, ON)]);
    accept_lists(&mut harness);
    assert!(harness.view().notice.is_some());
    harness.model.notice = None;
    act(&mut harness, VideoIntent::Watch(webcam(BOB)));
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let (number, _) = harness.model.share.views.in_flight().expect("list sent");
    let purpose = Purpose::Share(ShareRequest::Views(number));
    let model = &mut harness.model;
    model.request_answered(A, purpose, refused, &harness.states);
    assert_eq!(wanted(&harness), [(share(BOB), FULL, ON)]);
    accept_lists(&mut harness);
    done(&mut harness, VideoIntent::Watch(webcam(BOB)));
    let failed = ShareEvent::ViewFailed(webcam(BOB), ShareLabel::NoDecoder.translated());
    harness.model.share_event(failed, &harness.states);
    assert_eq!(wanted(&harness), [(share(BOB), FULL, ON)]);
    assert_eq!(harness.view().notice, None);
}

/// Only what is in my voice channel can be watched, and not mine.
#[test]
fn what_cannot_be_watched_is_not_asked() {
    let mut harness = in_voice(Role::Member);
    harness.message(A, started(ME, ShareAudio::WithAudio));
    let commands = act(&mut harness, VideoIntent::Watch(share(ME)));
    assert!(commands.is_empty(), "{commands:?}");
    assert!(act(&mut harness, VideoIntent::WatchAll).is_empty());
    let mut watched = two_shares();
    watch(&mut watched, BOB);
    // On a video that is not watched, nothing happens.
    for action in [
        VideoIntent::ToggleSound(share(CAROLE)),
        VideoIntent::ToggleLarge(share(CAROLE)),
        VideoIntent::OpenWindow(share(CAROLE)),
        VideoIntent::StopWatching(share(CAROLE)),
        VideoIntent::Drawn(share(CAROLE), DrawnSize::Large),
    ] {
        assert!(act(&mut watched, action).is_empty());
    }
    assert_eq!(wanted(&watched), [(share(BOB), FULL, ON)]);
}
