//! Each sentence of F474 that is a rule of the server.

use disvoice_protocol::h264::{baseline_sps, fake_picture_head};
use disvoice_protocol::{
    FrameRate, ShareDefinition, VideoBitrate, VideoDefinition, WebcamBitrate, WebcamDefinition,
};

use super::*;

const MS: Duration = Duration::from_millis(1);
const SMALL: usize = 100;

/// Limits of the shares: definition, pace and bitrate.
fn limits(definition: VideoDefinition, frame_rate: FrameRate, kbps: u32) -> VideoLimits {
    VideoLimits {
        share_definition: ShareDefinition::new(definition).unwrap(),
        share_frame_rate: frame_rate,
        share_bitrate: VideoBitrate::from_kbps(kbps).unwrap(),
        ..VideoLimits::default()
    }
}

/// 720p, 30 pictures per second, 8,000 kbit/s.
fn modest() -> Rules {
    let limits = limits(VideoDefinition::P720, FrameRate::Fps30, 8_000);
    Rules::of(&limits, VideoKind::Share, VideoVersion::Full)
}

fn wide() -> Rules {
    Rules::of(
        &VideoLimits::default(),
        VideoKind::Share,
        VideoVersion::Full,
    )
}

fn key(width: u32, height: u32) -> Contents {
    Contents::of(&fake_picture_head(Some((width, height))))
}

fn delta() -> Contents {
    Contents::of(&fake_picture_head(None))
}

/// Frame made of these units.
fn units(nals: &[&[u8]]) -> Contents {
    let units = nals.iter().map(|nal| [&[0, 0, 1], *nal].concat());
    Contents::of(&units.collect::<Vec<_>>().concat())
}

/// F474, size: the picture shown fits in the definition, cropping included,
/// and the coded one in its alignment to 16 pixels.
#[test]
fn a_size_fits_in_the_definition_and_its_alignment() {
    let now = Instant::now();
    for (width, height, expected) in [
        (1280, 720, Ok(())),
        (406, 720, Ok(())),
        (1282, 720, Err(Refusal::TooLarge)),
        (1280, 722, Err(Refusal::TooLarge)),
        (720, 1280, Err(Refusal::TooLarge)),
        (1920, 1080, Err(Refusal::TooLarge)),
    ] {
        let mut gate = Gate::new(modest(), now);
        let answer = gate.admit(&key(width, height), SMALL, now);
        assert_eq!(answer, expected, "{width}x{height}");
    }
    // 1080p is coded on 1,088 rows; hiding more than that is refused.
    let size = |coded| PictureSize {
        shown: (1920, 1080),
        coded,
    };
    assert!(fits(size((1920, 1088)), (1920, 1080)));
    assert!(!fits(size((1920, 1104)), (1920, 1080)));
    assert!(!fits(size((1936, 1088)), (1920, 1080)));
}

/// F474: nothing of a stream too large, unreadable or of unknown size; it
/// resumes at the first key frame that complies.
#[test]
fn a_stream_resumes_at_the_first_key_frame_that_complies() {
    let now = Instant::now();
    let mut gate = Gate::new(modest(), now);
    let bare = units(&[&[0x65, 0x88, 0x84]]);
    let cut = &baseline_sps(640, 360)[..6];
    let unreadable = units(&[cut, &[0x68, 0xce, 0x38, 0x80], &[0x65, 0x88, 0x84]]);
    assert_eq!(gate.admit(&bare, SMALL, now), Err(Refusal::UnknownSize));
    assert_eq!(gate.admit(&delta(), SMALL, now), Err(Refusal::UnknownSize));
    assert_eq!(
        gate.admit(&unreadable, SMALL, now),
        Err(Refusal::Unreadable)
    );
    assert_eq!(
        gate.admit(&key(1920, 1080), SMALL, now),
        Err(Refusal::TooLarge)
    );
    assert_eq!(gate.admit(&key(1280, 720), SMALL, now), Ok(()));
    assert_eq!(gate.admit(&delta(), SMALL, now), Ok(()));
    // Its size is known from then on.
    assert_eq!(gate.admit(&bare, SMALL, now), Ok(()));
    // An SPS out of a key frame is read as well.
    let smuggled = units(&[&baseline_sps(1920, 1080), &[0x41, 0x9a, 0x21]]);
    assert_eq!(gate.admit(&smuggled, SMALL, now), Err(Refusal::TooLarge));
}

/// F474: a key frame that refers to an SPS of before is judged on the largest
/// ever relayed, which a viewer still knows.
#[test]
fn a_former_size_does_not_come_back_unseen() {
    let now = Instant::now();
    let mut gate = Gate::new(wide(), now);
    assert_eq!(gate.admit(&key(1920, 1080), SMALL, now), Ok(()));
    gate.set_rules(modest(), now);
    let later = now + GRACE;
    assert_eq!(gate.admit(&key(1280, 720), SMALL, later), Ok(()));
    // SPS of 720p, but the slice refers to PPS 1, received earlier.
    let decoy = units(&[&baseline_sps(1280, 720), &[0x65, 0x88, 0x40]]);
    assert_eq!(decoy.kind, FrameKind::KeyWithoutSize);
    assert_eq!(gate.admit(&decoy, SMALL, later), Err(Refusal::TooLarge));
    assert_eq!(gate.admit(&key(1280, 720), SMALL, later), Ok(()));
}

/// F474: a size announced out of a key frame, allowed then, is no longer so
/// once the limit is lowered, for the frames that follow it as well.
#[test]
fn a_size_announced_by_an_ordinary_frame_holds_for_the_next_ones() {
    let now = Instant::now();
    let mut gate = Gate::new(wide(), now);
    assert_eq!(gate.admit(&key(1280, 720), SMALL, now), Ok(()));
    let grown = units(&[&baseline_sps(1920, 1080), &[0x41, 0x9a, 0x21]]);
    assert_eq!(gate.admit(&grown, SMALL, now), Ok(()));
    gate.set_rules(modest(), now);
    assert_eq!(gate.admit(&delta(), SMALL, now), Ok(()));
    let later = now + GRACE;
    assert_eq!(gate.admit(&delta(), SMALL, later), Err(Refusal::TooLarge));
    assert_eq!(gate.admit(&key(1280, 720), SMALL, later), Ok(()));
    assert_eq!(gate.admit(&delta(), SMALL, later), Ok(()));
}

/// Pictures relayed of a stream that sends `frame` every `interval` during
/// `seconds`.
fn relayed(gate: &mut Gate, frame: &Contents, interval: Duration, seconds: u64) -> u32 {
    let start = Instant::now();
    let mut now = start;
    let mut count = 0;
    gate.admit(&key(1280, 720), SMALL, now).unwrap();
    while now < start + Duration::from_secs(seconds) {
        if gate.admit(frame, SMALL, now).is_ok() {
            count += frame.pictures;
        }
        now += interval;
    }
    count
}

/// F474, pace: over n seconds, never more than n + 1 seconds of the limit
/// with its margin; two pictures hidden in a frame count as two.
#[test]
fn the_pace_holds_with_one_second_in_advance() {
    let now = Instant::now();
    let slice: &[u8] = &[0x41, 0x9a, 0x21];
    let double = units(&[slice, slice]);
    assert_eq!(double.pictures, 2);
    for (frame, interval) in [
        (delta(), Duration::from_secs(1) / 60),
        (delta(), MS),
        (double, Duration::from_secs(1) / 30),
    ] {
        let mut gate = Gate::new(modest(), now);
        let count = relayed(&mut gate, &frame, interval, 10);
        assert!(count <= 33 * 11, "{count}");
        assert!(count >= 33 * 10, "{count}");
    }
    // 10% of margin: 32 pictures per second under a limit of 30.
    let mut gate = Gate::new(modest(), now);
    let count = relayed(&mut gate, &delta(), Duration::from_secs(1) / 32, 60);
    assert!(count >= 32 * 60, "{count}");
}

/// F474, bitrate: same bound; a refused frame counts for nothing, neither in
/// bytes nor in pictures.
#[test]
fn a_refused_frame_counts_for_nothing() {
    let now = Instant::now();
    let mut gate = Gate::new(modest(), now);
    assert_eq!(gate.admit(&key(1280, 720), 900_000, now), Ok(()));
    for _ in 0..200 {
        assert_eq!(gate.admit(&delta(), 200_000, now), Err(Refusal::TooHeavy));
    }
    for _ in 0..32 {
        assert_eq!(gate.admit(&delta(), 1_000, now), Ok(()));
    }
    assert_eq!(gate.admit(&delta(), 1_000, now), Err(Refusal::TooFast));
    let next = now + Duration::from_secs(1);
    // The sound weighs on the picture, without being refused itself.
    gate.charge(1_000_000, next);
    assert_eq!(gate.admit(&delta(), 100_000, next), Err(Refusal::TooHeavy));
}

/// F474: each version has its own limits; the light one is fixed, its bitrate
/// the lowest of its own and of that of the admin.
#[test]
fn the_light_version_has_fixed_limits() {
    let at = |kbps| {
        let limits = limits(VideoDefinition::P1440, FrameRate::Fps60, kbps);
        Rules::of(&limits, VideoKind::Share, VideoVersion::Light)
    };
    assert_eq!(at(8_000).kbps, LIGHT_SHARE_MAX_KBPS);
    assert_eq!(at(1_000).kbps, 1_000);
    let now = Instant::now();
    let mut gate = Gate::new(at(8_000), now);
    let large = gate.admit(&key(1280, 720), SMALL, now);
    assert_eq!(large, Err(Refusal::TooLarge));
    assert_eq!(gate.admit(&key(960, 540), SMALL, now), Ok(()));
    // 17 pictures per second, the key frame included.
    let accepted = (0..60).filter(|_| gate.admit(&delta(), SMALL, now).is_ok());
    assert_eq!(accepted.count(), 16);
}

/// F472 to F474: a webcam has its own limits, whatever those of the shares;
/// its pace is fixed, and so is all of its light version.
#[test]
fn a_webcam_has_its_own_limits() {
    let limits = VideoLimits {
        webcam_definition: WebcamDefinition::new(VideoDefinition::P720).unwrap(),
        webcam_bitrate: WebcamBitrate::new(1_500).unwrap(),
        ..VideoLimits::default()
    };
    let full = Rules::of(&limits, VideoKind::Webcam, VideoVersion::Full);
    let light = Rules::of(&limits, VideoKind::Webcam, VideoVersion::Light);
    for (rules, definition, frame_rate, kbps) in
        [(full, (1280, 720), 30, 1_500), (light, (640, 360), 15, 500)]
    {
        let expected = Rules {
            definition,
            frame_rate,
            kbps,
        };
        assert_eq!(rules, expected);
    }
    assert_eq!(wide().definition, (2560, 1440), "the shares keep theirs");
}

/// F474, limit lowered: 2 seconds at most for the size and the pace, even if
/// it is lowered again meanwhile; the bitrate applies at once.
#[test]
fn a_lowered_limit_leaves_two_seconds_for_size_and_pace() {
    let start = Instant::now();
    let mut gate = Gate::new(wide(), start);
    assert_eq!(gate.admit(&key(2560, 1440), SMALL, start), Ok(()));
    let limits = limits(VideoDefinition::P1080, FrameRate::Fps30, 1_000);
    gate.set_rules(
        Rules::of(&limits, VideoKind::Share, VideoVersion::Full),
        start,
    );
    let soon = start + 1_000 * MS;
    assert_eq!(gate.admit(&delta(), 125_001, soon), Err(Refusal::TooHeavy));
    let burst = (0..200).filter(|_| gate.admit(&delta(), SMALL, soon).is_ok());
    assert_eq!(burst.count(), 66, "still the pace of 60");
    gate.set_rules(modest(), soon);
    let last = start + 1_999 * MS;
    assert_eq!(gate.admit(&key(2560, 1440), SMALL, last), Ok(()));
    // 1440p is over, 1080p still has a second.
    let over = start + GRACE;
    assert_eq!(gate.admit(&delta(), SMALL, over), Err(Refusal::TooLarge));
    assert_eq!(gate.admit(&key(1920, 1080), SMALL, over), Ok(()));
    let over = soon + GRACE;
    assert_eq!(gate.admit(&delta(), SMALL, over), Err(Refusal::TooLarge));
    assert_eq!(gate.admit(&key(1280, 720), SMALL, over), Ok(()));
    let burst = (0..200).filter(|_| gate.admit(&delta(), SMALL, over).is_ok());
    assert_eq!(burst.count(), 32);
    // Raised, a limit applies at once.
    gate.set_rules(wide(), over);
    assert_eq!(gate.admit(&key(2560, 1440), SMALL, over), Ok(()));
}
