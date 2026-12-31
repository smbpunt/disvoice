//! What turns the webcam off, or ends its preview (F476, F486), without a
//! network: each cause asks the engine to release the camera, and nothing turns
//! it on again.

use std::time::Duration;

use crate::state::Role;
use disvoice_protocol::{ErrorCode, SharePolicy, ShareStopReason};

use super::launcher_menu::rights;
use super::share::{A, go_live, in_voice, share_commands, share_request};
use super::webcam::{
    act, close, effects, engine, filming, previewed, problem, share, started, state, stop, stopped,
};
use super::{Harness, SALON, channel};
use crate::app::command::{Command, ShareCommand, ShareRequest, WebcamCommand};
use crate::app::intent::{Intent, LauncherIntent, WebcamIntent};
use crate::app::model::share::MAX_RETRIES;
use crate::app::model::{ShareEvent, WebcamEvent};
use crate::app::view::{CameraPreviewView, WebcamSendingView};
use crate::servers::{ConnectionStatus, RetryCause, ServerEventKind, VoiceStatus};

const OFF: (CameraPreviewView, WebcamSendingView, bool) =
    (CameraPreviewView::Off, WebcamSendingView::Off, false);

/// Another voice channel.
const OTHER: u64 = 9;

/// In voice, camera in the launcher or filming for the channel.
fn with_camera(sent: bool) -> Harness {
    let mut harness = in_voice(Role::Member);
    if sent {
        filming(&mut harness);
    } else {
        previewed(&mut harness);
    }
    harness
}

fn cut() -> ServerEventKind {
    ServerEventKind::Status(ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: RetryCause::Lost,
    })
}

/// F486: launcher closed, other tab, other kind of source.
#[test]
fn a_camera_not_sent_is_released_with_the_launcher() {
    let mut harness = with_camera(false);
    let commands = close(&mut harness);
    assert_eq!(effects(&commands), [WebcamCommand::EndPreview]);
    assert_eq!(share_request(&commands), None);
    assert_eq!(state(&harness), OFF);
}

/// F476: voice left, lost, or the server out of reach: everything closes, the
/// preview included.
#[test]
fn leaving_voice_or_losing_the_server_turns_the_camera_off() {
    let voice = ServerEventKind::Voice;
    let causes = [
        voice(VoiceStatus::Left),
        voice(VoiceStatus::Refused(channel(SALON), ErrorCode::NotFound)),
        // Moved, or gone to another channel.
        voice(VoiceStatus::Joining(channel(OTHER))),
        cut(),
    ];
    for sent in [false, true] {
        for cause in &causes {
            let mut harness = with_camera(sent);
            let commands = harness.event(A, cause.clone());
            let closed = share_commands(&commands).contains(&ShareCommand::Close);
            assert!(closed, "{cause:?}: {commands:?}");
            assert_eq!(state(&harness), OFF, "{cause:?}");
        }
    }
}

/// F476: the voice link lost, the place kept: the server is told, otherwise the
/// webcam would stay announced without an image.
#[test]
fn a_dropped_voice_link_turns_the_webcam_off_on_the_server_too() {
    let mut harness = with_camera(true);
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    let commands = harness.event(A, ServerEventKind::Voice(dropped));
    let off = ShareCommand::Webcam(WebcamCommand::Stop);
    assert_eq!(share_commands(&commands), [off, ShareCommand::Close]);
    let request = Some((stop(), ShareRequest::StopWebcam));
    assert_eq!(share_request(&commands), request);
}

/// F476: turned off by an administrator or by the right of the channel, before
/// or after the answer of the server: said, and the camera is released.
#[test]
fn the_server_turns_the_webcam_off() {
    for (reason, notice) in [
        (
            ShareStopReason::StoppedByAdmin,
            "Un admin a éteint votre webcam",
        ),
        (
            ShareStopReason::NotAllowed,
            "La webcam n'est plus permise dans ce canal",
        ),
    ] {
        let mut harness = with_camera(true);
        let commands = harness.message(A, stopped(reason));
        assert_eq!(effects(&commands), [WebcamCommand::Stop]);
        assert_eq!(share_request(&commands), None);
        assert_eq!(harness.view().said(), Some(notice));
        assert_eq!(state(&harness), OFF);

        let mut harness = with_camera(false);
        share(&mut harness);
        harness.message(A, started());
        let commands = harness.message(A, stopped(reason));
        assert_eq!(effects(&commands), [WebcamCommand::Stop]);
        assert_eq!(state(&harness), OFF);
    }
}

/// F486: the right withdrawn while the camera is in the launcher: it has no use
/// any more. A camera chosen without the right is not opened.
#[test]
fn a_right_withdrawn_releases_the_camera_of_the_launcher() {
    let mut harness = with_camera(false);
    let commands = rights(&mut harness, SharePolicy::Everyone, SharePolicy::Nobody);
    assert_eq!(effects(&commands), [WebcamCommand::EndPreview]);
    assert_eq!(state(&harness), OFF);
    previewed(&mut harness);
    assert_eq!(state(&harness), OFF, "not opened again");
}

/// F476: the camera unplugged: said, and told to the server if it was filming.
#[test]
fn a_camera_that_goes_away_turns_the_webcam_off() {
    let mut harness = with_camera(true);
    let commands = engine(&mut harness, WebcamEvent::CameraEnded);
    assert_eq!(effects(&commands), [WebcamCommand::Stop]);
    let request = Some((stop(), ShareRequest::StopWebcam));
    assert_eq!(share_request(&commands), request);
    let gone = "La caméra n'est plus disponible : webcam éteinte";
    assert_eq!(harness.view().said(), Some(gone));

    let mut harness = with_camera(false);
    let commands = engine(&mut harness, WebcamEvent::PreviewEnded);
    assert_eq!(effects(&commands), [WebcamCommand::EndPreview]);
    assert_eq!(share_request(&commands), None);
    assert_eq!(state(&harness), OFF);
    let gone = "La caméra choisie n'est plus disponible";
    assert_eq!(problem(&harness).as_deref(), Some(gone));
}

fn lost(harness: &mut Harness) -> Vec<Command> {
    let lost = ShareEvent::SessionLost;
    harness.model.share_event(lost, &harness.states)
}

/// F457, F476: the video link lost alone: the webcam and the share resume
/// together, a few times in a row; then both stop.
#[test]
fn a_webcam_resumes_with_the_share_then_both_stop() {
    let mut harness = with_camera(true);
    go_live(&mut harness, disvoice_protocol::ShareAudio::Silent);
    for _ in 0..MAX_RETRIES {
        let commands = lost(&mut harness);
        assert_eq!(share_commands(&commands), [ShareCommand::Resume(A)]);
        assert_eq!(share_request(&commands), None, "nothing to announce");
        assert_eq!(state(&harness).1, WebcamSendingView::On);
    }
    let commands = lost(&mut harness);
    let off = ShareCommand::Webcam(WebcamCommand::Stop);
    assert_eq!(share_commands(&commands), [off, ShareCommand::StopSending]);
    assert_eq!(state(&harness), OFF);
    // One text for the link lost, not one for each of what it carried.
    let once = "Partage interrompu : liaison vidéo perdue";
    assert_eq!(harness.view().said(), Some(once));
    harness.close_notice();
    assert_eq!(harness.view().said(), None);

    // Alone, it resumes too, and says why it stops.
    let mut harness = with_camera(true);
    for _ in 0..MAX_RETRIES {
        let commands = lost(&mut harness);
        assert_eq!(share_commands(&commands), [ShareCommand::Resume(A)]);
    }
    lost(&mut harness);
    let notice = "Webcam éteinte : liaison vidéo perdue";
    assert_eq!(harness.view().said(), Some(notice));
}

/// F457: the share stopped, the webcam goes on, and the other way round.
#[test]
fn stopping_one_does_not_stop_the_other() {
    let both = || {
        let mut harness = with_camera(true);
        go_live(&mut harness, disvoice_protocol::ShareAudio::Silent);
        harness
    };
    let mut harness = both();
    harness.intent(Intent::Share(crate::app::intent::ShareIntent::Stop));
    assert_eq!(state(&harness).1, WebcamSendingView::On);
    let mut harness = both();
    act(&mut harness, WebcamIntent::Stop);
    assert!(harness.view().share.sending.is_some_and(|share| share.live));
}

/// F486: a window come over the launcher does not keep the camera on: closing
/// the launcher and turning the webcam off always go through.
#[test]
fn a_popup_does_not_keep_a_camera_on() {
    let close = Intent::Launcher(LauncherIntent::Close);
    let stop = Intent::Webcam(WebcamIntent::Stop);
    for (sent, action, effect) in [
        (false, close, WebcamCommand::EndPreview),
        (true, stop, WebcamCommand::Stop),
    ] {
        let mut harness = with_camera(sent);
        harness.intent(Intent::OpenAddServer);
        let commands = harness.intent(action);
        assert_eq!(effects(&commands), [effect]);
        assert_eq!(state(&harness), OFF);
    }
}

/// F476: the server found again, or the channel joined again: the webcam never
/// comes back by itself.
#[test]
fn the_webcam_never_comes_back_by_itself() {
    let mut harness = with_camera(true);
    harness.event(A, cut());
    let mut commands = harness.connect(1, "Alpha", Role::Member);
    commands.extend(harness.intent(Intent::JoinVoice(channel(SALON))));
    let linked = VoiceStatus::Connected(channel(SALON));
    commands.extend(harness.event(A, ServerEventKind::Voice(linked)));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    assert_eq!(state(&harness), OFF);
}
