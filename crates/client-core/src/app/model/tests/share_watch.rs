//! Watched share, without a network: one at a time, switch, refusal then
//! new request, session lost then resumed, stop by an admin,
//! fullscreen, saved share volume.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareAudio, ShareStopReason, VideoKind,
    VideoRequest, VideoSlot, VideoView, VideoViews, ViewAudio, ViewMark, ViewVersion,
};

use super::share::{A, in_voice, share_commands, share_request, started};
use super::{BOB, Harness, SALON, channel, user};
use crate::app::command::{Command, Purpose, ShareCommand, ShareRequest};
use crate::app::intent::{Intent, ShareIntent, Slider};
use crate::app::model::ShareEvent;
use crate::app::model::share::MAX_RETRIES;
use crate::servers::{RequestError, ServerEventKind, VoiceStatus};

/// Third participant, who also shares.
pub(super) const CAROLE: u64 = 3;

/// Fourth participant.
const DAVE: u64 = 4;

/// In the room, Bob and Carole share.
pub(super) fn two_shares() -> Harness {
    let mut harness = in_voice(Role::Member);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    harness.message(A, started(CAROLE, ShareAudio::Silent));
    harness
}

/// Empty list of views, asked for by these effects.
pub(super) fn watches_nothing(commands: &[Command]) -> bool {
    let request = share_request(commands);
    request.is_some_and(|(message, _)| {
        let views = VideoViews::default();
        message == ClientMessage::Video(VideoRequest::SetVideoViews { views })
    })
}

/// The session receives this share and nothing else, in full and with its
/// sound, under this number.
pub(super) fn receive(sharer: u64, mark: u8) -> ShareCommand {
    let view = VideoView {
        slot: VideoSlot::FIRST,
        mark: ViewMark(mark),
        user_id: user(sharer),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::On,
    };
    ShareCommand::Receive {
        server: A,
        views: VideoViews::new(vec![view]).expect("one view"),
    }
}

pub(super) fn watch_answer(
    harness: &mut Harness,
    sharer: u64,
    result: Result<(), RequestError>,
) -> Vec<Command> {
    let (number, watched) = harness.model.share.views.in_flight().expect("list sent");
    assert_eq!(watched, Some(user(sharer)), "answer to another list");
    let purpose = Purpose::Share(ShareRequest::Views(number));
    harness
        .model
        .request_answered(A, purpose, result, &harness.states)
}

/// Request and acceptance of `sharer`'s share, once the end of the previous
/// watching is accepted.
pub(super) fn watch(harness: &mut Harness, sharer: u64) {
    if let Some((number, _)) = harness.model.share.views.in_flight() {
        let purpose = Purpose::Share(ShareRequest::Views(number));
        let answered = harness
            .model
            .request_answered(A, purpose, Ok(()), &harness.states);
        assert!(answered.is_empty(), "{answered:?}");
    }
    let commands = harness.intent(Intent::Share(ShareIntent::Watch(user(sharer))));
    let asked = harness.model.share.views.wanted().as_slice();
    let mark = asked.first().expect("a view asked for").mark.0;
    assert_eq!(share_commands(&commands), [receive(sharer, mark)]);
    let commands = watch_answer(harness, sharer, Ok(()));
    assert!(share_commands(&commands).is_empty(), "{commands:?}");
}

/// F120: only one share watched; watching another replaces it.
#[test]
fn one_share_is_watched_at_a_time() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let viewer = harness.view().share.viewer.expect("watched share");
    assert_eq!(
        (viewer.title.as_str(), viewer.status),
        ("Écran de bob", None)
    );
    // The same: nothing to redo.
    assert!(
        harness
            .intent(Intent::Share(ShareIntent::Watch(user(BOB))))
            .is_empty()
    );

    watch(&mut harness, CAROLE);
    let view = harness.view();
    let viewer = view.share.viewer.expect("watched share");
    assert_eq!(viewer.sharer, user(CAROLE));
    assert_eq!(viewer.status.as_deref(), Some("Sans son"));
    let salon = harness
        .server_view()
        .groups
        .into_iter()
        .flat_map(|group| group.channels)
        .find(|item| item.id == channel(SALON))
        .expect("salon");
    let watched: Vec<_> = salon.shares.iter().filter(|item| item.watching).collect();
    assert_eq!(watched.len(), 1);
    assert_eq!(watched[0].sharer, user(CAROLE));
    assert!(
        salon
            .shares
            .iter()
            .all(|item| item.can_watch && !item.can_stop)
    );
}

/// Refusal to watch: the old share resumes, then a new
/// request goes through.
#[test]
fn a_refused_watch_resumes_the_previous_share_then_a_new_one_works() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Share(ShareIntent::Watch(user(CAROLE))));
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, CAROLE, refused);
    // Under its first number: its picture goes on.
    assert_eq!(share_commands(&commands), [receive(BOB, 1)]);
    let view = harness.view();
    assert_eq!(
        view.notice.as_deref(),
        Some("Impossible de regarder ce partage : ce partage s'est arrêté")
    );
    assert_eq!(view.share.viewer.expect("repris").sharer, user(BOB));

    watch(&mut harness, CAROLE);
    assert_eq!(
        harness.view().share.viewer.expect("watched").sharer,
        user(CAROLE)
    );
}

/// Refusal without a previous share: nothing watched any more.
#[test]
fn a_refused_first_watch_shows_nothing() {
    let mut harness = two_shares();
    harness.intent(Intent::Share(ShareIntent::Watch(user(BOB))));
    let refused = Err(RequestError::Rejected(ErrorCode::InvalidState));
    let commands = watch_answer(&mut harness, BOB, refused);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let view = harness.view();
    assert!(view.share.viewer.is_none());
    assert_eq!(
        view.notice.as_deref(),
        Some("Impossible de regarder ce partage : rejoignez le canal vocal de ce partage")
    );
}

/// `screen` session lost: the watched share is requested again, at most
/// three times in a row; an established session resets the count.
#[test]
fn a_lost_session_is_resumed_a_few_times() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    for _ in 0..2 {
        let commands = harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        assert_eq!(share_commands(&commands), [receive(BOB, 1)]);
        assert!(share_request(&commands).is_some(), "the list leaves again");
        let viewer = harness.view().share.viewer.expect("en reprise");
        assert_eq!(viewer.status.as_deref(), Some("Demande de l'image…"));
        watch_answer(&mut harness, BOB, Ok(()));
    }
    harness
        .model
        .share_event(ShareEvent::SessionUp, &harness.states);
    for _ in 0..MAX_RETRIES {
        let commands = harness
            .model
            .share_event(ShareEvent::SessionLost, &harness.states);
        assert_eq!(share_commands(&commands).len(), 1);
        watch_answer(&mut harness, BOB, Ok(()));
    }
    let commands = harness
        .model
        .share_event(ShareEvent::SessionLost, &harness.states);
    assert!(watches_nothing(&commands));
    let view = harness.view();
    assert!(view.share.viewer.is_none());
    assert_eq!(
        view.notice.as_deref(),
        Some("Partage regardé interrompu : liaison vidéo perdue")
    );
}

/// F124: stopped by an admin, the viewer sees it; fullscreen
/// left with it.
#[test]
fn an_admin_stop_is_seen_by_the_viewer() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    harness.intent(Intent::Share(ShareIntent::ToggleFullscreen));
    assert!(
        harness
            .view()
            .share
            .viewer
            .expect("watched")
            .place
            .fullscreen()
    );
    let stopped = ServerMessage::ShareStopped {
        user_id: user(BOB),
        channel_id: channel(SALON),
        reason: ShareStopReason::StoppedByAdmin,
    };
    let commands = harness.message(A, stopped);
    assert_eq!(share_commands(&commands), [ShareCommand::Unwatch]);
    let view = harness.view();
    assert!(view.share.viewer.is_none() && !harness.model.share.viewer.fullscreen());
    // Witness: nothing displayed, only the sound (F136).
    assert_eq!(view.notice, None);
    assert!(commands.iter().any(|command| matches!(
        command,
        Command::Cue(crate::audio::CueKind::ShareStoppedByAdmin)
    )));
}

/// F124: an admin sees "Stop" on another's share.
#[test]
fn an_admin_can_stop_another_share() {
    let mut harness = in_voice(Role::Admin);
    harness.message(A, started(BOB, ShareAudio::WithAudio));
    let commands = harness.intent(Intent::Share(ShareIntent::StopOther(user(BOB))));
    let stop = ClientMessage::StopShare { user_id: user(BOB) };
    assert_eq!(
        share_request(&commands),
        Some((stop, ShareRequest::StopOther))
    );
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let purpose = Purpose::Share(ShareRequest::StopOther);
    harness
        .model
        .request_answered(A, purpose, refused, &harness.states);
    assert!(
        harness
            .view()
            .notice
            .is_some_and(|notice| notice.starts_with("Arrêt du partage impossible"))
    );
}

/// F123: the share's volume is set from the watched share and
/// saved with the audio settings.
#[test]
fn the_share_volume_is_saved() {
    let mut harness = two_shares();
    watch(&mut harness, BOB);
    let commands = harness.click(Slider::ShareVolume, 250);
    let [Command::SaveAudio(prefs)] = commands.as_slice() else {
        panic!("enregistrement attendu : {commands:?}");
    };
    assert_eq!(prefs.audio.share_volume.percent(), 50);
    let volume = harness.view().share.viewer.expect("watched").volume;
    assert_eq!((volume.value.as_str(), volume.permille), ("50 %", 250));
}

/// Quick switch: Bob watches Carole, requests another share then a
/// third immediately stopped. The server accepts the first, refuses the
/// second: it is the first, which the server sends, that is displayed.
#[test]
fn a_quick_switch_refused_resumes_what_the_server_sends() {
    let mut harness = two_shares();
    harness.message(A, started(DAVE, ShareAudio::WithAudio));
    watch(&mut harness, CAROLE);
    harness.intent(Intent::Share(ShareIntent::Watch(user(BOB))));
    harness.intent(Intent::Share(ShareIntent::Watch(user(DAVE))));
    assert!(share_commands(&watch_answer(&mut harness, BOB, Ok(()))).is_empty());
    let refused = Err(RequestError::Rejected(ErrorCode::NotFound));
    let commands = watch_answer(&mut harness, DAVE, refused);
    assert_eq!(share_commands(&commands), [receive(BOB, 2)]);
}

/// "Watch" is only offered once the voice link is established.
#[test]
fn watching_needs_an_established_voice_link() {
    let mut harness = two_shares();
    let can_watch = |harness: &Harness| {
        harness
            .server_view()
            .groups
            .into_iter()
            .flat_map(|group| group.channels)
            .flat_map(|item| item.shares)
            .any(|share| share.can_watch)
    };
    assert!(can_watch(&harness));
    let dropped = VoiceStatus::Interrupted(channel(SALON));
    harness.event(A, ServerEventKind::Voice(dropped));
    assert!(!can_watch(&harness));
}
