//! The router judges the pace of the senders, not its own.

use std::time::Duration;

use disvoice_protocol::h264::fake_picture_head;
use disvoice_protocol::{
    FrameRate, ShareAudio, TrackRole, VideoKind, VideoSlot, VideoVersion, VideoView, ViewAudio,
    ViewMark, ViewVersion,
};
use str0m::format::{Codec, CodecExtra, CodecSpec, FormatParams, PayloadParams};
use str0m::media::{Frequency, MediaTime};
use tokio::sync::Semaphore;

use super::*;

const SHARER: u64 = 1;
const VIEWER: u64 = 2;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Picture received at `at`.
fn frame(keyframe: bool, at: Instant) -> Arc<MediaData> {
    let spec = CodecSpec {
        codec: Codec::H264,
        clock_rate: Frequency::NINETY_KHZ,
        channels: None,
        format: FormatParams::default(),
    };
    Arc::new(MediaData {
        mid: "v".into(),
        pt: 108.into(),
        rid: None,
        params: PayloadParams::new(108.into(), None, spec),
        time: MediaTime::ZERO,
        network_time: at,
        seq_range: 1.into()..=1.into(),
        contiguous: true,
        data: fake_picture_head(keyframe.then_some((640, 360))).into(),
        ext_vals: Default::default(),
        codec_extra: CodecExtra::None,
        last_sender_info: None,
        audio_start_of_talk_spurt: false,
    })
}

/// Pictures relayed out of `count` sent at `rate` per second, under a limit of
/// 30, when a late router reads them all at once.
fn relayed_at_once(rate: u32, count: u32) -> usize {
    let (orders, _orders) = mpsc::unbounded_channel();
    let (deliveries, mut delivered) = mpsc::channel(count as usize);
    let limits = VideoLimits {
        share_frame_rate: FrameRate::Fps30,
        ..VideoLimits::default()
    };
    let shard = ShardLink { orders, deliveries };
    let (lowered, _lowered) = mpsc::unbounded_channel();
    let mut router = Router::new(limits, vec![shard], lowered);
    let start = Instant::now();
    let slot = VideoSlot::FIRST;
    let view = VideoView {
        slot,
        mark: ViewMark(1),
        user_id: user(SHARER),
        kind: VideoKind::Share,
        version: ViewVersion::Full,
        audio: ViewAudio::Off,
    };
    router.on_voice(
        VoiceEvent::ShareStarted(user(SHARER), ShareAudio::Silent),
        start,
    );
    router.on_voice(VoiceEvent::Views(user(VIEWER), vec![view]), start);
    for (id, role) in [
        (SHARER, TrackRole::ShareFull),
        (VIEWER, TrackRole::View { slot }),
    ] {
        router.on_event(ShardEvent::Tracks {
            user: user(id),
            session: SessionId(id),
            roles: vec![role],
        });
    }
    let places = Arc::new(Semaphore::new(1));
    for index in 0..count {
        let at = start + Duration::from_secs(1) * index / rate;
        let frame = frame(index == 0, at);
        router.on_event(ShardEvent::Picture {
            stream: Stream::of(user(SHARER), VideoKind::Share, VideoVersion::Full),
            contents: Contents::of(&frame.data),
            incoming: Incoming {
                frame,
                at,
                place: Arc::clone(&places).try_acquire_owned().unwrap(),
            },
        });
    }
    std::iter::from_fn(|| delivered.try_recv().ok()).count()
}

/// F474: ten seconds of an honest sender, read in one go after a delay of the
/// server, are not taken for a burst.
#[test]
fn a_late_router_refuses_nothing_to_an_honest_sender() {
    assert_eq!(relayed_at_once(30, 300), 300);
}

/// F474: nor does its delay help a sender who goes too fast.
#[test]
fn a_late_router_still_refuses_what_goes_too_fast() {
    let relayed = relayed_at_once(60, 600);
    assert!((33..100).contains(&relayed), "{relayed} pictures");
}
