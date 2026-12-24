//! List of views sent to the server (protocol 12, rules of use): one in
//! flight, sent again when a video of the channel starts or stops.

use disvoice_protocol::{
    ClientMessage, ErrorCode, ServerMessage, ShareAudio, ShareStopReason, VideoEvent, VideoRequest,
};

use super::share::{A, share_commands, share_request, started};
use super::share_watch::{CAROLE, two_shares, watch, watch_answer, watches_nothing};
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::{Command, ShareCommand};
use crate::app::intent::{Intent, ShareIntent};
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

fn click(harness: &mut Harness, intent: ShareIntent) -> Vec<Command> {
    harness.intent(Intent::Share(intent))
}

/// Each video of another that starts or stops in my channel sends the same
/// list again, under the same number: what is shown does not move.
#[test]
fn the_list_leaves_again_when_a_video_starts_or_stops() {
    let mut harness = two_shares();
    assert_eq!(list(&harness.message(A, stopped(CAROLE))), None);
    watch(&mut harness, BOB);
    let (user_id, channel_id) = (user(DAVE), channel(SALON));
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
        let answered = watch_answer(&mut harness, BOB, Ok(()));
        assert!(answered.is_empty(), "{answered:?}");
    }
    // Mine is not one I could watch.
    let commands = harness.message(A, started(ME, ShareAudio::Silent));
    assert_eq!(list(&commands), None);
}

/// Several clicks and events during the wait: a single list leaves with the
/// answer, the last one, and only its share is shown.
#[test]
fn one_list_flies_at_a_time() {
    let mut harness = two_shares();
    let commands = click(&mut harness, ShareIntent::Watch(user(BOB)));
    assert_eq!(list(&commands), Some(vec![(BOB, 1)]));
    let commands = click(&mut harness, ShareIntent::Watch(user(CAROLE)));
    assert_eq!(share_commands(&commands), [ShareCommand::AwaitView(A)]);
    assert_eq!(list(&commands), None);
    let commands = harness.message(A, started(DAVE, ShareAudio::Silent));
    assert_eq!(list(&commands), None);

    let commands = watch_answer(&mut harness, BOB, Ok(()));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
    assert_eq!(list(&commands), Some(vec![(CAROLE, 2)]));
    let commands = watch_answer(&mut harness, CAROLE, Ok(()));
    let view = ShareCommand::View {
        server: A,
        sharer: user(CAROLE),
    };
    assert_eq!(share_commands(&commands), [view]);
    assert_eq!(list(&commands), None);
}

/// Stopped while the request is in flight: the empty list follows its
/// answer, accepted or not (it may be the answer that got lost), and
/// nothing is shown nor said.
#[test]
fn stopping_during_the_wait_ends_with_nothing_watched() {
    let refused = Err(RequestError::Rejected(ErrorCode::InvalidState));
    for answer in [Ok(()), refused] {
        let mut harness = two_shares();
        click(&mut harness, ShareIntent::Watch(user(BOB)));
        let commands = click(&mut harness, ShareIntent::StopWatching);
        assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
        assert_eq!(list(&commands), None);
        let commands = watch_answer(&mut harness, BOB, answer);
        assert!(share_commands(&commands).is_empty(), "{commands:?}");
        assert!(watches_nothing(&commands));
        let view = harness.view();
        assert!(view.share.viewer.is_none() && view.notice.is_none());
    }
}

/// Voice link dropped, place kept by the server: it stops sending the
/// watched share, even with a list in flight; the next watching starts anew.
#[test]
fn a_dropped_voice_link_withdraws_what_was_watched() {
    for answered in [true, false] {
        let mut harness = two_shares();
        click(&mut harness, ShareIntent::Watch(user(BOB)));
        if answered {
            watch_answer(&mut harness, BOB, Ok(()));
        }
        let dropped = VoiceStatus::Interrupted(channel(SALON));
        let commands = harness.event(A, ServerEventKind::Voice(dropped));
        assert_eq!(share_commands(&commands), [ShareCommand::Close]);
        assert!(watches_nothing(&commands));
        assert!(harness.view().share.viewer.is_none());

        let linked = VoiceStatus::Connected(channel(SALON));
        harness.event(A, ServerEventKind::Voice(linked));
        let commands = click(&mut harness, ShareIntent::Watch(user(BOB)));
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
    let commands = watch_answer(&mut harness, BOB, refused);
    assert!(commands.is_empty(), "{commands:?}");
    let view = harness.view();
    assert_eq!(view.share.viewer.expect("watched").sharer, user(BOB));
    assert_eq!(view.notice, None);
}
