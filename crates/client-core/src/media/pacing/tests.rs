//! Tests of the bitrate and pace rules.

use disvoice_protocol::{VideoBitrate, VideoKind, VideoLimits, VideoVersion, WantedVersions};

use super::split::{Demand, MAX_ESTIMATE_KBPS};
use super::*;

fn cap(kbps: u32) -> VideoBitrate {
    VideoBitrate::from_kbps(kbps).unwrap()
}

fn terms(smoothness: Smoothness, share_bitrate: VideoBitrate) -> Terms {
    let quality = ShareQuality {
        smoothness,
        ..ShareQuality::default()
    };
    let limits = VideoLimits {
        share_bitrate,
        ..VideoLimits::default()
    };
    Terms::share(quality, &limits)
}

fn pacing(version: VideoVersion, smoothness: Smoothness, cap: VideoBitrate) -> Pacing {
    Pacing::new(*terms(smoothness, cap).version(version))
}

fn full(smoothness: Smoothness, cap: VideoBitrate) -> Pacing {
    pacing(VideoVersion::Full, smoothness, cap)
}

/// What a share asks of the link for these versions.
fn demand(smoothness: Smoothness, cap_kbps: u32, versions: &[VideoVersion]) -> Demand {
    let versions = WantedVersions::new(versions.to_vec()).unwrap();
    Demand {
        share: terms(smoothness, cap(cap_kbps)).demand(&versions),
        ..Demand::default()
    }
}

fn target(smoothness: Smoothness, cap_kbps: u32, estimate: Option<u32>) -> EncoderTarget {
    let mut pacing = full(smoothness, cap(cap_kbps));
    if let Some(estimate) = estimate {
        let (kind, version) = (VideoKind::Share, VideoVersion::Full);
        let demand = demand(smoothness, cap_kbps, &[version]);
        pacing.set_room(Some(demand.room(kind, version, estimate)));
    }
    pacing.target(Instant::now())
}

#[test]
fn nominal_bitrates_under_the_default_cap() {
    // 4 Mbit/s targeted and 6 at most at 30 frames per second.
    let standard = target(Smoothness::Standard, 8_000, None);
    assert_eq!(
        standard,
        EncoderTarget {
            bitrate_kbps: 4_000,
            max_bitrate_kbps: 6_000,
            frame_rate: 30
        }
    );
    // 6 and 8 at 60, but the 8 Mbit/s ceiling also counts sound and
    // keeps a margin: the peak is brought down below it.
    let fluid = target(Smoothness::Fluid, 8_000, None);
    assert_eq!(fluid.bitrate_kbps, 6_000);
    assert_eq!(fluid.max_bitrate_kbps, (8_000 - 128) * 85 / 100);
    assert_eq!(fluid.frame_rate, 60);
    let generous = target(Smoothness::Fluid, 20_000, Some(50_000));
    assert_eq!(generous.max_bitrate_kbps, 8_000);
}

#[test]
fn a_weak_network_lowers_the_frame_rate_not_the_bitrate_floor() {
    // Comfortable estimate: nothing changes.
    assert_eq!(
        target(Smoothness::Standard, 8_000, Some(20_000)).frame_rate,
        30
    );
    // 3 Mbit/s estimated: reduced bitrate, pace still full.
    let reduced = target(Smoothness::Standard, 8_000, Some(3_000));
    assert_eq!(reduced.bitrate_kbps, 3_000 * 85 / 100 - 128);
    assert_eq!(reduced.max_bitrate_kbps, reduced.bitrate_kbps);
    assert_eq!(reduced.frame_rate, 30);
    // 1 Mbit/s: under half of the target bitrate, the pace drops.
    let weak = target(Smoothness::Standard, 8_000, Some(1_000));
    assert_eq!(weak.bitrate_kbps, 722);
    assert_eq!(weak.frame_rate, 30 * 722 * 2 / 4_000);
    // Collapse: never under 5 frames per second, nor under the
    // minimum bitrate.
    assert_eq!(target(Smoothness::Standard, 8_000, Some(100)).frame_rate, 5);
    assert_eq!(
        target(Smoothness::Standard, 8_000, Some(100)).bitrate_kbps,
        MIN_BITRATE_KBPS
    );
    assert_eq!(
        target(Smoothness::Standard, 8_000, Some(0)).bitrate_kbps,
        MIN_BITRATE_KBPS
    );
}

#[test]
fn the_bitrate_floor_stays_under_the_lowest_cap() {
    // Minimum server ceiling, too-big key frames: the bitrate
    // reduced to 30% would fall below the floor, which stays under the
    // ceiling.
    let mut pacing = full(Smoothness::Standard, cap(1_000));
    let start = Instant::now();
    for _ in 0..10 {
        pacing.judge_keyframe(100_000, start);
    }
    let floor = pacing.target(start);
    assert_eq!(floor.bitrate_kbps, MIN_BITRATE_KBPS);
    assert!(floor.max_bitrate_kbps >= floor.bitrate_kbps);
    const { assert!(MIN_BITRATE_KBPS < (1_000 - SHARE_AUDIO_KBPS) * 85 / 100) };
}

#[test]
fn an_estimate_from_the_network_is_bounded() {
    // An oversized estimate (forged packet, wrong counter) does not
    // overflow the computation: it is the same as no limit.
    for estimate in [u32::MAX, u32::MAX / 85 + 1, MAX_ESTIMATE_KBPS + 1] {
        assert_eq!(
            target(Smoothness::Fluid, 20_000, Some(estimate)),
            target(Smoothness::Fluid, 20_000, None)
        );
    }
}

#[test]
fn the_server_cap_bounds_everything_and_follows_its_changes() {
    let mut pacing = full(Smoothness::Standard, cap(1_000));
    let low = pacing.target(Instant::now());
    assert_eq!(low.bitrate_kbps, (1_000 - 128) * 85 / 100);
    assert!(low.frame_rate < 30);
    let raised = terms(Smoothness::Standard, cap(20_000));
    pacing.follow(*raised.version(VideoVersion::Full));
    assert_eq!(pacing.target(Instant::now()).bitrate_kbps, 4_000);
}

#[test]
fn keyframes_stay_under_half_a_second_of_cap() {
    let start = Instant::now();
    let mut pacing = full(Smoothness::Standard, cap(8_000));
    // 8,000 kbit/s: one second is 1 MB, the limit is 500 KB.
    assert_eq!(pacing.keyframe_budget(), 500_000);
    assert_eq!(pacing.judge_keyframe(400_000, start), KeyframeVerdict::Send);
    assert_eq!(pacing.target(start).bitrate_kbps, 4_000);
    assert_eq!(
        pacing.judge_keyframe(700_000, start),
        KeyframeVerdict::SendAndSlowDown
    );
    let slowed = pacing.target(start).bitrate_kbps;
    assert_eq!(slowed, 4_000 * 70 / 100);
    assert_eq!(
        pacing.judge_keyframe(1_000_001, start),
        KeyframeVerdict::Drop
    );
    assert!(pacing.target(start).bitrate_kbps < slowed);
    for _ in 0..2 {
        assert_eq!(
            pacing.judge_keyframe(2_000_000, start),
            KeyframeVerdict::Drop
        );
    }
    let floor = 4_000 * 30 / 100;
    assert_eq!(pacing.target(start).bitrate_kbps, floor);
    // At the lowest, a key frame that is still too big cannot go out:
    // the state is returned, not a silent loop.
    assert_eq!(
        pacing.judge_keyframe(2_000_000, start),
        KeyframeVerdict::Unsendable
    );
    assert_eq!(pacing.judge_keyframe(400_000, start), KeyframeVerdict::Send);
    // Ten seconds without a too-big key frame: the bitrate returns.
    let later = start + OVERSIZE_RECOVERY;
    assert_eq!(pacing.target(later).bitrate_kbps, 4_000);
    // At the minimum ceiling, the limit is 62.5 KB.
    assert_eq!(
        full(Smoothness::Fluid, cap(1_000)).keyframe_budget(),
        62_500
    );
}

#[test]
fn the_frame_gate_keeps_the_average_rate() {
    let mut gate = FrameGate::default();
    // Capture at 60 frames per second, target pace 30: one in two.
    let admitted = (0..60u32)
        .filter(|index| gate.admit(Duration::from_secs(1) * *index / 60, 30))
        .count();
    assert_eq!(admitted, 30);
    // Capture at 30 with jitter, target pace 30: all pass.
    let mut gate = FrameGate::default();
    let admitted = (0..30u64)
        .filter(|index| {
            let jitter = if index % 2 == 0 { 3 } else { 0 };
            gate.admit(Duration::from_millis(index * 1000 / 30 + jitter), 30)
        })
        .count();
    assert_eq!(admitted, 30);
    // A pause in the capture does not cause a burst.
    assert!(gate.admit(Duration::from_secs(5), 30));
    assert!(!gate.admit(Duration::from_millis(5_010), 30));
}

/// F468: the link is asked for what the wanted versions need, no more; at
/// that estimate, the full version goes out at its target bitrate.
#[test]
fn the_desired_bitrate_is_that_of_the_wanted_versions() {
    let desired = |smoothness, cap_kbps, versions: &[VideoVersion]| {
        demand(smoothness, cap_kbps, versions).desired_kbps()
    };
    let (full, light) = (VideoVersion::Full, VideoVersion::Light);
    assert_eq!(desired(Smoothness::Fluid, 8_000, &[]), 0);
    assert_eq!(desired(Smoothness::Fluid, 8_000, &[light]), 1_000);
    for (smoothness, cap_kbps) in [
        (Smoothness::Standard, 8_000),
        (Smoothness::Fluid, 8_000),
        (Smoothness::Standard, 1_000),
    ] {
        let alone = desired(smoothness, cap_kbps, &[full]);
        assert_eq!(
            target(smoothness, cap_kbps, Some(alone)).bitrate_kbps,
            target(smoothness, cap_kbps, None).bitrate_kbps
        );
        let short = target(smoothness, cap_kbps, Some(alone * 9 / 10));
        assert!(short.bitrate_kbps < target(smoothness, cap_kbps, None).bitrate_kbps);
        let both = desired(smoothness, cap_kbps, &[light, full]);
        assert_eq!(both, alone + 1_000);
    }
}

/// F468: the light version keeps its own size of stream, whatever the quality
/// chosen, under its own ceiling or the server's if it is lower. F456: the full
/// one follows a new quality at once.
#[test]
fn each_version_has_its_own_target() {
    let now = Instant::now();
    let mut light = pacing(VideoVersion::Light, Smoothness::Fluid, cap(20_000));
    let expected = EncoderTarget {
        bitrate_kbps: 800,
        max_bitrate_kbps: (2_500 - 128) * 85 / 100,
        frame_rate: 15,
    };
    assert_eq!(light.target(now), expected);
    // The first image of a dense text, 254 KB, fits in one second of its
    // ceiling (T171).
    assert_eq!(light.judge_keyframe(156_250, now), KeyframeVerdict::Send);
    let verdict = light.judge_keyframe(254_000, now);
    assert_eq!(verdict, KeyframeVerdict::SendAndSlowDown);
    let mut capped = pacing(VideoVersion::Light, Smoothness::Standard, cap(1_000));
    assert_eq!(capped.target(now).bitrate_kbps, (1_000 - 128) * 85 / 100);
    assert_eq!(capped.keyframe_budget(), 62_500);

    let mut changed = full(Smoothness::Standard, cap(8_000));
    assert_eq!(changed.target(now).frame_rate, 30);
    let fluid = terms(Smoothness::Fluid, cap(8_000));
    changed.follow(*fluid.version(VideoVersion::Full));
    assert_eq!(changed.target(now), target(Smoothness::Fluid, 8_000, None));
}
