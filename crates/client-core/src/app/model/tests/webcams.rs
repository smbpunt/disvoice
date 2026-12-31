//! Webcams of the others in the call (F478, F481) and mine (F480), without a
//! network: received at once, hidden and shown again, at the place of the
//! photos.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{
    SelfVoice, ServerMessage, ShareAudio, ShareStopReason, SpeakingState, VideoEvent,
    VoiceJoinReason,
};

use super::alerts::voice_joined;
use super::call::call;
use super::share::{A, go_live, in_voice};
use super::share_watch::{CAROLE, accept_lists, share, two_shares, watch};
use super::storage::{TestClock, advance};
use super::videos::{Asked, FULL, LIGHT, OFF, ON, PAUSED, act, done, sent, wanted, webcam};
use super::webcam::filming;
use super::{BOB, DISCUSSION, Harness, ME, SALON, channel, open_card, user};
use crate::app::intent::{Intent, LauncherIntent, LauncherTab, VideoIntent};
use crate::app::view::{
    CallStatus, ParticipantView, SeatFace, SeatNoteView, SpeakingView, TileStage, TileView,
    VideoButton, ViewerFeed,
};
use crate::app::window_follow::WindowOf;
use crate::desktop::{WindowLook, WindowSeen};
use crate::media::ShareSupport;
use crate::servers::{ServerEventKind, VoiceStatus};

pub(super) fn on(id: u64) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStarted {
        user_id: user(id),
        channel_id: channel(SALON),
    })
}

pub(super) fn off(id: u64) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id: user(id),
        channel_id: channel(SALON),
        reason: ShareStopReason::Stopped,
    })
}

/// In voice with Bob, whose webcam is on and received.
pub(super) fn bob_films() -> Harness {
    let mut harness = in_voice(Role::Member);
    harness.model.storage.clock = std::sync::Arc::new(TestClock::stopped());
    harness.message(A, on(BOB));
    accept_lists(&mut harness);
    harness
}

pub(super) fn light(ids: &[u64]) -> Asked {
    ids.iter().map(|id| (webcam(*id), LIGHT, OFF)).collect()
}

fn face(harness: &Harness, id: u64) -> Option<SeatFace> {
    let call = call(harness).expect("call view");
    call.webcams.seat(user(id)).cloned()
}

pub(super) fn picture(harness: &Harness, id: u64) -> TileView {
    match face(harness, id) {
        Some(SeatFace::Picture(tile)) => *tile,
        other => panic!("picture expected: {other:?}"),
    }
}

pub(super) fn photo(harness: &Harness, id: u64) -> SeatNoteView {
    match face(harness, id) {
        Some(SeatFace::Photo(note)) => note,
        other => panic!("photo expected: {other:?}"),
    }
}

fn participant(harness: &Harness, id: u64) -> ParticipantView {
    let call = call(harness).expect("call view");
    let mut people = call.participants.into_iter();
    people
        .find(|one| one.user == user(id))
        .expect("in the room")
}

fn button(harness: &Harness) -> (String, bool, VideoIntent) {
    let button = call(harness).expect("call view").webcams.button;
    let button = button.expect("webcams of others");
    (button.label, button.shown, button.intent)
}

fn main_window(harness: &mut Harness, seen: WindowSeen) {
    let look = WindowLook {
        seen,
        fullscreen: false,
        overlapped: false,
    };
    let look = VideoIntent::Window(WindowOf::Main, Some(look));
    act(harness, look);
    advance(harness, Duration::from_millis(300));
    harness.model.settle_videos(&harness.states);
}

/// F478: a webcam already on is received as soon as the voice is linked, not
/// before; the ones turned on later too; without a click nor a sound. The
/// server is asked for nothing about mine.
#[test]
fn webcams_are_received_from_the_entry() {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", Role::Member);
    harness
        .model
        .set_share_support(ShareSupport::Available, true);
    harness.intent(Intent::SelectServer(A));
    harness.message(A, on(BOB));
    assert!(wanted(&harness).is_empty(), "not in the channel");
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert!(wanted(&harness).is_empty(), "not linked yet");
    let linked = VoiceStatus::Connected(channel(SALON));
    let commands = harness.event(A, ServerEventKind::Voice(linked));
    assert_eq!(sent(&commands), Some(light(&[BOB])));
    accept_lists(&mut harness);
    let commands = harness.message(A, on(CAROLE));
    assert_eq!(sent(&commands), Some(light(&[BOB, CAROLE])));
    accept_lists(&mut harness);
    harness.message(A, on(ME));
    assert_eq!(wanted(&harness), light(&[BOB, CAROLE]));
    // Turned off, it goes away by itself.
    harness.message(A, off(BOB));
    assert_eq!(wanted(&harness), light(&[CAROLE]));
    assert_eq!(face(&harness, BOB), None);
}

/// F478: hidden by its own button, it is no longer received, also once turned
/// off and on again; its photo is back, with what shows it again.
#[test]
fn a_hidden_webcam_is_not_received() {
    let mut harness = bob_films();
    harness.message(A, on(CAROLE));
    accept_lists(&mut harness);
    let tile = picture(&harness, BOB);
    let hide = tile.buttons.last().expect("buttons");
    assert_eq!(
        (hide.button, &*hide.label),
        (VideoButton::Hide, "Masquer la webcam")
    );
    done(&mut harness, hide.intent.expect("active"));
    assert_eq!(wanted(&harness), light(&[CAROLE]));
    let note = photo(&harness, BOB);
    assert_eq!((note.problem, &*note.hint), (None, "Afficher la webcam"));

    harness.message(A, off(BOB));
    harness.message(A, on(BOB));
    accept_lists(&mut harness);
    assert_eq!(wanted(&harness), light(&[CAROLE]), "still hidden");
    let (label, show) = photo(&harness, BOB).button.expect("shown again");
    assert_eq!(label, "Afficher la webcam");
    done(&mut harness, show);
    assert_eq!(wanted(&harness), light(&[BOB, CAROLE]));
    picture(&harness, BOB);
}

/// F478: all of them hidden from the header, the ones turned on later too, but
/// one can be shown alone; mine is not concerned. The choice ends with the
/// channel.
#[test]
fn all_the_webcams_are_hidden_until_the_channel_is_left() {
    let mut harness = bob_films();
    let hide = (
        String::from("Masquer les webcams"),
        true,
        VideoIntent::HideWebcams,
    );
    assert_eq!(button(&harness), hide);
    filming(&mut harness);
    done(&mut harness, VideoIntent::HideWebcams);
    assert!(wanted(&harness).is_empty());
    picture(&harness, ME);
    harness.message(A, on(CAROLE));
    assert!(wanted(&harness).is_empty(), "hidden too");
    let show = (
        String::from("Afficher les webcams"),
        false,
        VideoIntent::ShowWebcams,
    );
    assert_eq!(button(&harness), show);
    done(&mut harness, VideoIntent::Watch(webcam(CAROLE)));
    assert_eq!(wanted(&harness), light(&[CAROLE]));
    assert_eq!(button(&harness), hide);
    done(&mut harness, VideoIntent::HideWebcams);
    done(&mut harness, VideoIntent::ShowWebcams);
    assert_eq!(wanted(&harness), light(&[BOB, CAROLE]));

    // The voice link drops and comes back: the same channel.
    done(&mut harness, VideoIntent::HideWebcams);
    let voice = |harness: &mut Harness, status| {
        harness.event(A, ServerEventKind::Voice(status));
    };
    voice(&mut harness, VoiceStatus::Interrupted(channel(SALON)));
    voice(&mut harness, VoiceStatus::Connected(channel(SALON)));
    assert!(wanted(&harness).is_empty(), "still hidden");
    harness.intent(Intent::LeaveVoice);
    voice(&mut harness, VoiceStatus::Left);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    voice(&mut harness, VoiceStatus::Connected(channel(SALON)));
    assert_eq!(wanted(&harness), light(&[BOB, CAROLE]), "forgotten");
}

/// F478: the rectangle takes the place of the photo alone: the name, the
/// state, the ring and the microphone are the ones of any participant.
#[test]
fn a_rectangle_keeps_the_name_the_state_and_the_ring() {
    let mut without = in_voice(Role::Member);
    let mut with = bob_films();
    for harness in [&mut without, &mut with] {
        // Who speaks is told only in the channel where I am (F171).
        harness.message(A, voice_joined(ME, SALON, VoiceJoinReason::Joined));
        harness.message(
            A,
            ServerMessage::SpeakingChanged {
                user_id: user(BOB),
                channel_id: channel(SALON),
                state: SpeakingState::Speaking,
            },
        );
    }
    let bob = participant(&with, BOB);
    assert_eq!(bob, participant(&without, BOB));
    assert_eq!((&*bob.name, bob.status), ("bob", CallStatus::Speaking));
    assert_eq!(bob.speaking, SpeakingView::Speaking);
    let tile = picture(&with, BOB);
    assert!(tile.viewer.seated() && !tile.named);
    assert_eq!(tile.stage, TileStage::Video);
    assert_eq!(with.view().tiles_on_screen(), [tile]);
    assert!(with.view().mosaic().is_none(), "the large avatars stay");
    with.message(
        A,
        ServerMessage::SelfVoiceChanged {
            user_id: user(BOB),
            channel_id: channel(SALON),
            state: SelfVoice::Muted,
        },
    );
    let bob = participant(&with, BOB);
    assert_eq!((bob.status, bob.icons.len()), (CallStatus::Muted, 1));
}

/// F481: with a share watched, the webcams go to the row above, at the place
/// of the photos: they are none of the tiles, and the share stays alone, large
/// and in full.
#[test]
fn a_webcam_is_in_the_row_above_a_watched_share() {
    let mut harness = two_shares();
    harness.message(A, on(BOB));
    watch(&mut harness, CAROLE);
    accept_lists(&mut harness);
    let view = harness.view();
    let mosaic = view.mosaic().expect("the share");
    assert_eq!((mosaic.shape.shares, mosaic.shape.large), (1, None));
    assert_eq!(mosaic.tiles[0].viewer.video, share(CAROLE));
    let tile = picture(&harness, BOB);
    assert_eq!(view.tiles_on_screen(), [mosaic.tiles[0].clone(), tile]);
    let expected = [(share(CAROLE), FULL, ON), (webcam(BOB), LIGHT, OFF)];
    assert_eq!(wanted(&harness), expected);
    assert_eq!(participant(&harness, BOB).name, "bob");
}

/// F467: covered, the picture leaves the screen and the photo takes its place,
/// nothing else changes; behind a chat or a reduced window, it is not
/// received.
#[test]
fn a_webcam_out_of_sight_is_not_received() {
    let mut harness = bob_films();
    harness.intent(open_card(BOB));
    assert_eq!(picture(&harness, BOB).stage, TileStage::Covered);
    assert!(harness.view().tiles_on_screen().is_empty());
    assert_eq!(wanted(&harness), light(&[BOB]));
    harness.intent(Intent::Cancel);

    let paused = [(webcam(BOB), PAUSED, OFF)];
    harness.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert_eq!(wanted(&harness), paused);
    harness.intent(Intent::JoinVoice(channel(SALON)));
    assert_eq!(wanted(&harness), light(&[BOB]));
    main_window(&mut harness, WindowSeen::Reduced);
    assert_eq!(wanted(&harness), paused);
    main_window(&mut harness, WindowSeen::Visible);
    assert_eq!(wanted(&harness), light(&[BOB]));
}

/// F480: mine is at my place, from the pictures taken here, and nothing is
/// asked of the server for it; I can hide it from myself, it goes on for the
/// others.
#[test]
fn my_webcam_is_at_my_place_from_here() {
    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    let tile = picture(&harness, ME);
    assert_eq!(tile.viewer.feed, ViewerFeed::Own);
    assert_eq!(
        harness.view().tiles_on_screen(),
        std::slice::from_ref(&tile)
    );
    assert!(wanted(&harness).is_empty());
    assert!(call(&harness).expect("call").webcams.button.is_none());
    assert!(harness.model.own_webcam_in_sight(&harness.states));
    let launcher = LauncherIntent::Open(LauncherTab::Cameras);
    harness.intent(Intent::Launcher(launcher));
    assert!(!harness.model.own_webcam_in_sight(&harness.states));
    harness.intent(Intent::Launcher(LauncherIntent::Close));

    let hide = tile.buttons[0].intent.expect("active");
    assert!(
        act(&mut harness, hide).is_empty(),
        "nothing told, nothing cut"
    );
    assert!(!harness.model.own_webcam_in_sight(&harness.states));
    assert!(harness.model.webcam.is_live());
    let (_, show) = photo(&harness, ME).button.expect("shown again");
    act(&mut harness, show);
    picture(&harness, ME);
}

/// F465, F467: the windows are followed with only my own picture on screen, a
/// share or a webcam, also while something covers it; not without any.
#[test]
fn the_windows_matter_for_my_own_picture_too() {
    let mut harness = in_voice(Role::Member);
    assert!(!harness.view().follows_windows());
    go_live(&mut harness, ShareAudio::Silent);
    assert!(harness.view().follows_windows());
    act(&mut harness, VideoIntent::ToggleOwnShare);
    assert!(!harness.view().follows_windows());

    let mut harness = in_voice(Role::Member);
    harness.model.storage.clock = std::sync::Arc::new(TestClock::stopped());
    filming(&mut harness);
    assert!(harness.view().follows_windows());
    harness.intent(open_card(BOB));
    assert!(harness.view().follows_windows(), "covered");
    harness.intent(Intent::Cancel);
    main_window(&mut harness, WindowSeen::Reduced);
    assert!(!harness.model.own_webcam_in_sight(&harness.states));
    assert!(harness.view().follows_windows(), "to see it come back");
    main_window(&mut harness, WindowSeen::Visible);
    assert!(harness.model.own_webcam_in_sight(&harness.states));
}
