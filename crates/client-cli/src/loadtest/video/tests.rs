//! Summary and verdict of the videos, on made-up results.

use disvoice_protocol::{Bitrate, ChannelId, UserId};

use super::*;
use crate::loadtest::client::{ClientPlan, Part};
use crate::loadtest::music::{HeardMusic, MusicPart};
use crate::loadtest::stats::Counts;
use crate::screen::ScreenReport;

const LIMITS: VideoLimits = VideoLimits {
    max_first_frame_ms: 1000.0,
    max_extra_keyframes: Some(16),
};

/// Someone who watches one webcam, received like this for one second.
fn viewer(slow: bool, view: ViewReport) -> ClientResult {
    let screen = ScreenPart {
        films: !slow,
        slow,
        seen_webcams: 1,
        ..ScreenPart::default()
    };
    ClientResult {
        plan: ClientPlan {
            index: 0,
            channel: ChannelId::new(1).unwrap(),
            bitrate: Bitrate::from_kbps(64).unwrap(),
            part: Part::Listener,
            screen,
            music: MusicPart::Hears,
        },
        user: UserId::new(1).unwrap(),
        counts: Counts::default(),
        delays_us: Vec::new(),
        music: HeardMusic::default(),
        screen: Some(ScreenResult {
            report: ScreenReport {
                views: vec![view],
                received_bytes: 250_000,
                receiving: Duration::from_secs(1),
                ..ScreenReport::default()
            },
            lowered: slow,
        }),
    }
}

fn view(first_ms: u64, lost: u64) -> ViewReport {
    ViewReport {
        first: Some(Duration::from_millis(first_ms)),
        frames: 100,
        lost,
        extra_keyframes: lost,
        ..ViewReport::default()
    }
}

#[test]
fn a_slow_connection_is_counted_apart() {
    let clients = [
        viewer(false, view(100, 0)),
        viewer(false, view(300, 0)),
        viewer(true, view(5_000, 40)),
    ];
    let summary = summarize(&clients).unwrap();
    assert_eq!((summary.webcams, summary.viewers), (2, 3));
    assert_eq!((summary.views.count, summary.views.frames), (2, 200));
    assert!((summary.views.total_mbps - 4.0).abs() < 1e-9);
    assert!((summary.views.most_mbps - 2.0).abs() < 1e-9);
    assert_eq!(summary.lowered, 0);
    let slow = summary.slow.as_ref().unwrap();
    assert_eq!((slow.people, slow.lowered, slow.views.lost), (1, 1, 40));
    assert_eq!(verdict(&summary, LIMITS), []);
}

#[test]
fn verdict_requires_whole_streams_and_quick_images() {
    let passes = |view| {
        let summary = summarize(&[viewer(false, view)]).unwrap();
        verdict(&summary, LIMITS)
    };
    assert_eq!(passes(view(900, 0)), []);
    assert_eq!(passes(view(1_500, 0)), [VideoFailure::FirstFrame(1500.0)]);
    assert_eq!(passes(view(900, 3)), [VideoFailure::Lost(3)]);
    let blind = ViewReport::default();
    assert_eq!(passes(blind), [VideoFailure::Blind(1)]);
    let frozen = ViewReport {
        frozen: true,
        ..view(900, 0)
    };
    assert_eq!(passes(frozen), [VideoFailure::Frozen(1)]);
    let disturbed = |extra_keyframes| ViewReport {
        extra_keyframes,
        ..view(900, 0)
    };
    assert_eq!(passes(disturbed(16)), []);
    assert_eq!(passes(disturbed(17)), [VideoFailure::ExtraKeyframes(17)]);
    let changes = ViewReport {
        changes: vec![Duration::from_millis(1_200)],
        unanswered: 2,
        starts_without_keyframe: 1,
        ..view(900, 0)
    };
    assert_eq!(
        passes(changes),
        [
            VideoFailure::Unanswered(2),
            VideoFailure::NotKeyframeFirst(1),
            VideoFailure::Change(1200.0)
        ]
    );
}

/// Even slow, a connection must never show a video under the name of another.
#[test]
fn a_misplaced_picture_fails_even_on_a_slow_connection() {
    let misplaced = ViewReport {
        misplaced: 1,
        ..view(100, 0)
    };
    let clients = [viewer(false, view(100, 0)), viewer(true, misplaced)];
    let summary = summarize(&clients).unwrap();
    assert_eq!(verdict(&summary, LIMITS), [VideoFailure::Misplaced(1)]);
}
