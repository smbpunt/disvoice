//! List of views sent to the server (protocol 12, rules of use): one in
//! flight, sent again when a video of the channel starts or stops.

use disvoice_protocol::{
    ClientMessage, ErrorCode, ServerMessage, ShareAudio, ShareStopReason, VideoEvent, VideoKind,
    VideoRequest,
};

use super::share::{A, share_commands, share_request, started};
use super::share_watch::{
    CAROLE, only_viewer, share, two_shares, watch, watch_answer, watches_nothing,
};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::{Command, ShareCommand};
use crate::app::intent::{Intent, Slider, VideoIntent};
use crate::app::model::ShareEvent;
use crate::audio::{HeardShares, UserVolume};
use crate::i18n::ShareLabel;
use crate::media::VideoId;
use crate::servers::{RequestError, ServerEventKind, VoiceStatus};

const DAVE: u64 = 4;

/// Sharer and `mark` of each view of the list these effects send.
fn list(commands: &[Command]) -> Option<Vec<(u64, u8)>> {
    let (message, _) = share_request(commands)?;
    let ClientMessage::Video(VideoRequest::SetVideoViews { views }) = message else {
        panic!("list of views expected: {message:?}");
    };
    let views = views.as_slice().iter();
    Some(
        views
            .map(|view| (view.user_id.get(), view.mark.0))
            .collect(),
    )
}

fn stopped(sharer: u64) -> ServerMessage {
    ServerMessage::ShareStopped {
        user_id: user(sharer),
        channel_id: channel(SALON),
        reason: ShareStopReason::Stopped,
    }
}

fn click(harness: &mut Harness, intent: VideoIntent) -> Vec<Command> {
    harness.intent(Intent::Video(intent))
}

/// Each video of another that starts or stops in my channel sends the same
/// list again, under the same number: what is shown does not move.
#[test]
fn the_list_leaves_again_when_a_video_starts_or_stops() {
    let mut harness = two_shares();
    assert_eq!(list(&harness.message(A, stopped(CAROLE))), None);
    watch(&mut harness, BOB);
    let (user_id, channel_id) = (user(DAVE), channel(SALON));
    // His webcam would be added to the list.
    harness.intent(Intent::Video(VideoIntent::HideWebcams));
    let webcam_started = VideoEvent::WebcamStarted {
        user_id,
        channel_id,
    };
    let webcam_stopped = VideoEvent::WebcamStopped {
        user_id,
        channel_id,
        reason: ShareStopReason::Stopped,
    };
    for message in [
        started(CAROLE, ShareAudio::Silent),
        stopped(CAROLE),
        ServerMessage::Video(webcam_started),
        ServerMessage::Video(webcam_stopped),
    ] {
        let commands = harness.message(A, message);
        assert_eq!(list(&commands), Some(vec![(BOB, 1)]));
        assert!(share_commands(&commands).is_empty());
        let answered = watch_answer(&mut harness, &[BOB], Ok(()));
        assert!(answered.is_empty(), "{answered:?}");
    }
    // Mine is not one I could watch.
    let commands = harness.message(A, started(ME, ShareAudio::Silent));
    assert_eq!(list(&commands), None);
}

/// Several clicks and events during the wait: a single list leaves with the
/// answer, the last one; the session follows the last click at once.
#[test]
fn one_list_flies_at_a_time() {
    let mut harness = two_shares();
    let commands = click(&mut harness, VideoIntent::Watch(share(BOB)));
    assert_eq!(list(&commands), Some(vec![(BOB, 1)]));
    let commands = click(&mut harness, VideoIntent::Watch(share(CAROLE)));
    let views = harness.model.share.views.wanted().clone();
    let both = ShareCommand::Receive { server: A, views };
    assert_eq!(share_commands(&commands), [both]);
    assert_eq!(list(&commands), None);
    let commands = harness.message(A, started(DAVE, ShareAudio::Silent));
    assert_eq!(list(&commands), None);

    let commands = watch_answer(&mut harness, &[BOB], Ok(()));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    assert_eq!(list(&commands), Some(vec![(BOB, 1), (CAROLE, 2)]));
    // The session already awaits that one.
    let commands = watch_answer(&mut harness, &[BOB, CAROLE], Ok(()));
    assert!(commands.is_empty(), "{commands:?}");
}

/// Stopped while the request is in flight: the empty list follows its
/// answer, accepted or not (it may be the answer that got lost), and
/// nothing is shown nor said.
#[test]
fn stopping_during_the_wait_ends_with_nothing_watched() {
    let refused = Err(RequestError::Rejected(ErrorCode::InvalidState));
    for answer in [Ok(()), refused] {
        let mut harness = two_shares();
        click(&mut harness, VideoIntent::Watch(share(BOB)));
        let commands = click(&mut harness, VideoIntent::StopWatching(share(BOB)));
        assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
        assert_eq!(list(&commands), None);
        let commands = watch_answer(&mut harness, &[BOB], answer);
        assert!(share_commands(&commands).is_empty(), "{commands:?}");
        assert!(watches_nothing(&commands));
        let view = harness.view();
        assert!(view.share.viewers.is_empty() && view.notice.is_none());
    }
}

/// Voice link dropped, place kept by the server: it stops sending the
/// watched share, even with a list in flight; the next watching starts anew.
#[test]
fn a_dropped_voice_link_withdraws_what_was_watched() {
    for answered in [true, false] {
        let mut harness = two_shares();
        click(&mut harness, VideoIntent::Watch(share(BOB)));
        if answered {
            watch_answer(&mut harness, &[BOB], Ok(()));
        }
        let dropped = VoiceStatus::Interrupted(channel(SALON));
        let commands = harness.event(A, ServerEventKind::Voice(dropped));
        assert_eq!(share_commands(&commands), [ShareCommand::Close]);
        assert!(watches_nothing(&commands));
        assert!(harness.view().share.viewers.is_empty());

        let linked = VoiceStatus::Connected(channel(SALON));
        harness.event(A, ServerEventKind::Voice(linked));
        let commands = click(&mut harness, VideoIntent::Watch(share(BOB)));
        assert_eq!(list(&commands), Some(vec![(BOB, 2)]));
    }
}

/// The list sent again is refused (request lost on the way): what is watched
/// stays, without a word.
#[test]
fn a_repeated_list_refused_changes_nothing() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.message(A, stopped(CAROLE));
    let refused = Err(RequestError::Rejected(ErrorCode::InvalidState));
    let commands = watch_answer(&mut harness, &[BOB], refused);
    assert!(commands.is_empty(), "{commands:?}");
    let view = harness.view();
    assert_eq!(only_viewer(&harness).video, share(BOB));
    assert_eq!(view.notice, None);
}

/// F463: the audio chain hears the share one wants to watch, at its volume,
/// from the click on, and no other.
#[test]
fn the_audio_plan_follows_what_is_watched() {
    let mut harness = two_shares();
    let heard = |harness: &Harness| {
        let plan = harness.model.audio_plan(&harness.states);
        plan.expect("in voice").shares
    };
    let at = |sharer, percent| {
        let volume = UserVolume::from_percent(percent).expect("volume");
        HeardShares::new([(user(sharer), volume)])
    };
    assert_eq!(heard(&harness), HeardShares::default());
    click(&mut harness, VideoIntent::Watch(share(BOB)));
    assert_eq!(heard(&harness), at(BOB, 100));
    watch_answer(&mut harness, &[BOB], Ok(()));
    harness.click(Slider::ShareVolume(user(BOB)), 250);
    assert_eq!(heard(&harness), at(BOB, 50));
    // Another one is added without its sound, refused or not.
    click(&mut harness, VideoIntent::Watch(share(CAROLE)));
    assert_eq!(heard(&harness), at(BOB, 50));
    click(&mut harness, VideoIntent::ToggleSound(share(BOB)));
    assert_eq!(heard(&harness), HeardShares::default());
    click(&mut harness, VideoIntent::ToggleSound(share(CAROLE)));
    assert_eq!(heard(&harness), at(CAROLE, 50));
    click(&mut harness, VideoIntent::StopWatching(share(CAROLE)));
    assert_eq!(heard(&harness), HeardShares::default());
}

/// The webcam of the person whose share is watched cannot be decoded: the
/// share goes on.
#[test]
fn a_webcam_that_fails_does_not_stop_the_share_of_the_same_person() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let share = VideoId::share(user(BOB));
    let webcam = VideoId {
        kind: VideoKind::Webcam,
        ..share
    };
    let mut fails = |video| {
        let failed = ShareEvent::ViewFailed(video, ShareLabel::NoDecoder.translated());
        harness.model.share_event(failed, &harness.states)
    };
    assert!(fails(webcam).is_empty());
    assert_eq!(share_commands(&fails(share)), [ShareCommand::Unwatch]);
}
