use disvoice_protocol::h264::{baseline_sps, fake_picture_head};

use super::*;

const PPS: &[u8] = &[0x68, 0xce, 0x38, 0x80];
/// PPS 1, which refers to SPS 0.
const PPS_1: &[u8] = &[0x68, 0x53, 0x80];
/// Slices that start at macroblock 0, then 1, with PPS 0.
const IDR: &[u8] = &[0x65, 0x88, 0x84];
const DELTA: &[u8] = &[0x41, 0x9a, 0x21];
const DELTA_REST: &[u8] = &[0x41, 0x46, 0xa1];
/// The same start with PPS 1.
const DELTA_1: &[u8] = &[0x41, 0x99, 0x21];

fn frame(nals: &[&[u8]]) -> Vec<u8> {
    let units = nals.iter().map(|nal| [&[0, 0, 1], *nal].concat());
    units.collect::<Vec<_>>().concat()
}

fn contents(nals: &[&[u8]]) -> Contents {
    Contents::of(&frame(nals))
}

#[test]
fn a_key_frame_brings_its_size() {
    let read = Contents::of(&fake_picture_head(Some((1280, 720))));
    let size = PictureSize {
        shown: (1280, 720),
        coded: (1280, 720),
    };
    assert_eq!(read.kind, FrameKind::KeyWithSize);
    assert_eq!(read.announced, Some(size));
    assert_eq!((read.pictures, read.unreadable), (1, false));
    let read = Contents::of(&fake_picture_head(None));
    assert_eq!((read.kind, read.announced), (FrameKind::Delta, None));
    assert!(!read.is_keyframe());
}

/// F474: several SPSs, wherever they are; the largest is kept.
#[test]
fn the_largest_size_of_a_frame_counts() {
    let (small, large) = (baseline_sps(640, 360), baseline_sps(1920, 1080));
    for nals in [
        [&small[..], &large, PPS, IDR],
        [&large, &small, PPS, IDR],
        [&small, PPS, IDR, &large],
    ] {
        let read = contents(&nals);
        assert_eq!(read.announced.unwrap().shown, (1920, 1080));
        assert_eq!(read.kind, FrameKind::KeyWithSize);
    }
    // Out of a key frame, it is read too.
    let read = contents(&[&large, DELTA]);
    assert_eq!(read.kind, FrameKind::Delta);
    assert_eq!(read.announced.unwrap().shown, (1920, 1080));
}

/// F474: a key frame whose slices refer to anything but an SPS placed
/// before them does not say its size.
#[test]
fn a_key_frame_may_not_say_its_size() {
    let sps = baseline_sps(640, 360);
    for nals in [
        &[IDR][..],
        &[&sps, IDR],
        &[PPS, IDR],
        &[&sps, PPS_1, IDR],
        &[IDR, &sps, PPS],
        // One slice with its size does not vouch for the other.
        &[IDR, &sps, PPS, IDR],
    ] {
        assert_eq!(contents(nals).kind, FrameKind::KeyWithoutSize, "{nals:?}");
    }
}

/// F474: pictures hidden in the same frame are counted; the slices of a
/// single picture are not.
#[test]
fn hidden_pictures_are_counted() {
    let sps = baseline_sps(640, 360);
    let delimiter: &[u8] = &[0x09, 0xf0];
    for (nals, pictures) in [
        (&[DELTA][..], 1),
        (&[DELTA, DELTA_REST], 1),
        (&[DELTA, DELTA], 2),
        (&[DELTA, DELTA_REST, DELTA, DELTA_REST], 2),
        (&[DELTA, delimiter, DELTA_REST], 2),
        (&[DELTA, PPS, DELTA_REST], 2),
        (&[DELTA, DELTA_1], 2),
        (&[&sps, PPS, IDR, DELTA], 2),
        (&[delimiter], 1),
        (&[], 1),
    ] {
        assert_eq!(contents(nals).pictures, pictures, "{nals:?}");
    }
}

#[test]
fn unreadable_units_are_told() {
    let sps = baseline_sps(1920, 1080);
    assert!(contents(&[&sps[..6], PPS, IDR]).unreadable);
    assert!(contents(&[&sps, PPS, &[0x65]]).unreadable);
    assert!(contents(&[&[0x67], DELTA]).unreadable);
    assert!(!contents(&[&sps, PPS, IDR]).unreadable);
    // Any bytes at all: no panic.
    for length in 0..64 {
        let _ = Contents::of(&vec![0; length]);
        let _ = Contents::of(&vec![0xff; length]);
    }
}

/// A viewer unpacks a network packet hidden in a unit (types 24 to 29): what
/// it holds would escape this reading. Pictures of other profiles neither.
#[test]
fn units_that_no_client_sends_are_unreadable() {
    let sps = baseline_sps(3840, 2160);
    let length = u8::try_from(sps.len()).unwrap();
    let packet = [&[0x78, 0, length], &sps[..]].concat();
    assert!(contents(&[DELTA, &packet]).unreadable);
    for kind in (0..=31u8).filter(|kind| ![1, 5, 7, 8].contains(kind)) {
        let read = contents(&[DELTA, &[0x60 | kind, 0x80]]);
        assert_eq!(read.unreadable, !matches!(kind, 6 | 9..=14), "{kind}");
    }
    assert!(contents(&[&[0x68, 0], DELTA]).unreadable, "PPS");
}

/// The cost of a frame is bounded, however many units it holds.
#[test]
fn a_frame_of_countless_units_is_unreadable() {
    assert!(!contents(&[DELTA; MAX_UNITS]).unreadable);
    let read = contents(&[DELTA; MAX_UNITS + 1]);
    assert!(read.unreadable);
    assert_eq!(read.pictures as usize, MAX_UNITS);
}

/// F474: only the parameters that the relay really sends vouch for the size:
/// the last SPS and the last PPS in front of a unit, if they fit in a packet.
#[test]
fn parameters_that_do_not_leave_vouch_for_nothing() {
    let sps = baseline_sps(640, 360);
    // SPS 1, of 32 × 32 pixels.
    let other: &[u8] = &[0x67, 66, 0xe0, 31, 0x56, 0x89, 0x64];
    assert_eq!(Sps::read(other).map(|sps| sps.id), Some(1));
    let filler: &[u8] = &[0x06, 0x05, 0x01, 0x5a, 0x80];
    let mut long = sps.clone();
    long.resize(MAX_PARAMETER_BYTES, 0x5a);
    for (nals, kind) in [
        (&[&sps, other, PPS, IDR][..], FrameKind::KeyWithoutSize),
        (&[&sps, PPS, PPS_1, IDR], FrameKind::KeyWithoutSize),
        (&[&long, PPS, IDR], FrameKind::KeyWithoutSize),
        (
            &[&sps, PPS, filler, other, PPS_1, IDR],
            FrameKind::KeyWithSize,
        ),
    ] {
        assert_eq!(contents(nals).kind, kind, "{nals:?}");
    }
}

/// F474: a reference picture and one that is not are two pictures.
#[test]
fn a_change_of_reference_is_a_new_picture() {
    let rest = [DELTA_REST[0] & 0x1f, DELTA_REST[1], DELTA_REST[2]];
    assert_eq!(contents(&[DELTA, &rest]).pictures, 2);
}
