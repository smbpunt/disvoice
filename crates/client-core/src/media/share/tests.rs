//! Tests of the state of outgoing and watched shares.

use disvoice_protocol::{ChannelId, ErrorCode, VideoLimits, VideoVersion};

use super::*;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

#[test]
fn audio_is_announced_only_if_its_capture_started() {
    assert_eq!(announced_audio(true), ShareAudio::WithAudio);
    assert_eq!(announced_audio(false), ShareAudio::Silent);
}

#[test]
fn the_sharer_starts_and_restarts_on_keyframes() {
    let mut share = OutgoingShare::default();
    // Nothing before the session is established (str0m would lose the write)
    // nor before someone receives it.
    assert_eq!(share.plan(), FramePlan::Skip);
    share.set_open(true);
    assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
    // A non-key frame does not satisfy the request.
    share.sent(false);
    assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
    share.sent(true);
    assert_eq!(share.plan(), FramePlan::Encode { keyframe: false });
    share.keyframe_requested();
    assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
    // The viewers go on in the meantime.
    assert!(share.admits(false));
    share.sent(true);
    share.lost();
    assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
    // What a late encoder still gives refers to the lost image.
    assert!(!share.admits(false) && share.admits(true));
    share.sent(true);
    // Session lost then reopened, or watched again: the stream starts again
    // from zero.
    share.set_open(false);
    assert_eq!(share.plan(), FramePlan::Skip);
    share.set_open(true);
    assert_eq!(share.plan(), FramePlan::Encode { keyframe: true });
}

#[test]
fn the_viewer_decodes_from_a_keyframe_and_asks_again_after_a_loss() {
    let start = Instant::now();
    let mut gate = WatchGate::default();
    // Before the first key frame: ignored, and requested right away
    // (the server's may have been lost during a switch), then no
    // more than once per interval. No sound either.
    assert_eq!(
        gate.on_frame(true, false, start),
        FrameVerdict::SkipAndRequest
    );
    assert_eq!(gate.on_frame(true, false, start), FrameVerdict::Skip);
    assert!(!gate.audio_allowed());
    let missed = start + KEYFRAME_REQUEST_INTERVAL;
    assert_eq!(
        gate.on_frame(true, false, missed),
        FrameVerdict::SkipAndRequest
    );
    assert_eq!(gate.on_frame(true, true, missed), FrameVerdict::Decode);
    assert!(gate.audio_allowed());
    assert_eq!(gate.on_frame(true, false, missed), FrameVerdict::Decode);
    // Lost packets: PLI, then wait for the key frame; the sound
    // continues.
    let lost = missed + KEYFRAME_REQUEST_INTERVAL;
    assert_eq!(
        gate.on_frame(false, false, lost),
        FrameVerdict::SkipAndRequest
    );
    assert_eq!(gate.on_frame(true, false, lost), FrameVerdict::Skip);
    assert!(gate.audio_allowed());
    // The request is repeated if the key frame is late, no more than once
    // per interval.
    let later = lost + KEYFRAME_REQUEST_INTERVAL;
    assert_eq!(
        gate.on_frame(true, false, later),
        FrameVerdict::SkipAndRequest
    );
    assert_eq!(gate.on_frame(true, true, later), FrameVerdict::Decode);
    // Decoding error: same thing.
    let broken = later + Duration::from_millis(1);
    assert!(!gate.lost(broken));
    assert_eq!(gate.on_frame(true, false, broken), FrameVerdict::Skip);
    assert!(gate.lost(broken + KEYFRAME_REQUEST_INTERVAL));
}

#[test]
fn an_answer_applied_before_the_first_keyframe_asks_for_one() {
    let start = Instant::now();
    let mut gate = WatchGate::default();
    assert!(gate.answered(start));
    // Not twice within the interval, nor once the key frame is received.
    assert!(!gate.answered(start));
    assert_eq!(gate.on_frame(true, true, start), FrameVerdict::Decode);
    assert!(!gate.answered(start + KEYFRAME_REQUEST_INTERVAL));
}

fn context(watched: Option<&VideoId>, offer: Option<u32>) -> SignalContext<'_> {
    SignalContext {
        me: user(1),
        watched: watched.map_or(&[], std::slice::from_ref),
        offer: offer.map(RequestId),
    }
}

#[test]
fn screen_signals_are_told_apart() {
    let stopped = |id, reason| ServerMessage::ShareStopped {
        user_id: user(id),
        channel_id: ChannelId::new(1).unwrap(),
        reason,
    };
    let admin = stopped(1, ShareStopReason::StoppedByAdmin);
    assert_eq!(
        ScreenSignal::from_message(&admin, &context(None, None)),
        Some(ScreenSignal::OwnEnded(
            VideoKind::Share,
            ShareStopReason::StoppedByAdmin
        ))
    );
    let other = stopped(2, ShareStopReason::LeftVoice);
    let [bob, carol] = [2, 3].map(|id| VideoId::share(user(id)));
    assert_eq!(
        ScreenSignal::from_message(&other, &context(Some(&bob), None)),
        Some(ScreenSignal::WatchedEnded(bob))
    );
    assert_eq!(
        ScreenSignal::from_message(&other, &context(Some(&carol), None)),
        None
    );
    let sdp = SessionDescription::new("v=0").unwrap();
    let screen = ServerMessage::SdpAnswer {
        session: MediaSession::Screen,
        sdp: sdp.clone(),
    };
    assert_eq!(
        ScreenSignal::from_message(&screen, &context(None, None)),
        Some(ScreenSignal::Answer(sdp.clone()))
    );
    let voice = ServerMessage::SdpAnswer {
        session: MediaSession::Voice,
        sdp,
    };
    assert_eq!(
        ScreenSignal::from_message(&voice, &context(None, None)),
        None
    );
    let limits = VideoLimits {
        share_bitrate: disvoice_protocol::VideoBitrate::from_kbps(6000).unwrap(),
        ..VideoLimits::default()
    };
    let changed = ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits });
    assert_eq!(
        ScreenSignal::from_message(&changed, &context(None, None)),
        Some(ScreenSignal::Limits(limits))
    );
    let versions = WantedVersions::new(vec![VideoVersion::Light]).unwrap();
    let wanted = |kind| {
        let versions = versions.clone();
        let event = VideoEvent::VideoVersionsWanted { kind, versions };
        ScreenSignal::from_message(&ServerMessage::Video(event), &context(None, None))
    };
    for kind in [VideoKind::Share, VideoKind::Webcam] {
        let signal = ScreenSignal::Wanted(kind, versions.clone());
        assert_eq!(wanted(kind), Some(signal));
    }
    let unrelated = ServerMessage::UserDisconnected { user_id: user(2) };
    assert_eq!(
        ScreenSignal::from_message(&unrelated, &context(Some(&bob), None)),
        None
    );
}

#[test]
fn only_the_error_of_the_pending_offer_refuses_it() {
    let error = |request: Option<u32>| ServerMessage::Error {
        request_id: request.map(RequestId),
        error: ErrorCode::InvalidState,
    };
    assert_eq!(
        ScreenSignal::from_message(&error(Some(7)), &context(None, Some(7))),
        Some(ScreenSignal::OfferRefused)
    );
    // Error of another request, without a request, or without a pending offer.
    assert_eq!(
        ScreenSignal::from_message(&error(Some(6)), &context(None, Some(7))),
        None
    );
    assert_eq!(
        ScreenSignal::from_message(&error(None), &context(None, Some(7))),
        None
    );
    assert_eq!(
        ScreenSignal::from_message(&error(Some(7)), &context(None, None)),
        None
    );
}

/// The share and the webcam of someone end apart.
#[test]
fn a_webcam_that_stops_is_not_the_share_of_the_same_person() {
    let stopped = ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id: user(2),
        channel_id: ChannelId::new(1).unwrap(),
        reason: ShareStopReason::Stopped,
    });
    let share = VideoId::share(user(2));
    let webcam = VideoId {
        kind: VideoKind::Webcam,
        ..share
    };
    let signal = |watched| ScreenSignal::from_message(&stopped, &context(Some(watched), None));
    assert_eq!(signal(&webcam), Some(ScreenSignal::WatchedEnded(webcam)));
    assert_eq!(signal(&share), None);
    let mine = ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id: user(1),
        channel_id: ChannelId::new(1).unwrap(),
        reason: ShareStopReason::StoppedByAdmin,
    });
    let ended = ScreenSignal::OwnEnded(VideoKind::Webcam, ShareStopReason::StoppedByAdmin);
    assert_eq!(
        ScreenSignal::from_message(&mine, &context(None, None)),
        Some(ended)
    );
}
