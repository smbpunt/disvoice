use image::codecs::gif::{GifEncoder, Repeat};
use image::{Delay, Rgba, RgbaImage};

use super::*;

/// Red, green and blue frames of 8×6, 50 ms each, looping.
const COLOURS: [[u8; 3]; 3] = [[200, 0, 0], [0, 200, 0], [0, 0, 200]];

pub(crate) fn gif(frames: usize, delay_ms: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        encoder
            .set_repeat(Repeat::Infinite)
            .unwrap_or_else(|error| panic!("{error}"));
        let frames = COLOURS.iter().cycle().take(frames).map(|[r, g, b]| {
            let image = RgbaImage::from_pixel(8, 6, Rgba([*r, *g, *b, 255]));
            Frame::from_parts(image, 0, 0, Delay::from_numer_denom_ms(delay_ms, 1))
        });
        encoder
            .encode_frames(frames)
            .unwrap_or_else(|error| panic!("{error}"));
    }
    bytes
}

/// Dominant channel of a BGRA frame: 0 red, 1 green, 2 blue.
fn colour(frame: &Frame) -> usize {
    let [b, g, r, _] = frame.buffer().get_pixel(0, 0).0;
    [r, g, b]
        .iter()
        .enumerate()
        .max_by_key(|(_, value)| **value)
        .map_or(0, |(index, _)| index)
}

fn colours(frames: &mut GifFrames, count: usize) -> Vec<usize> {
    (0..count)
        .map(|_| {
            colour(
                &frames
                    .next_frame()
                    .unwrap_or_else(|error| panic!("{error}")),
            )
        })
        .collect()
}

#[test]
fn frames_come_one_at_a_time_and_the_loop_starts_again() {
    let mut frames = GifFrames::new(gif(3, 50).into(), PictureUse::Thumbnail)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(colours(&mut frames, 7), [0, 1, 2, 0, 1, 2, 0]);
}

/// A GIF cut in the middle of its third frame gives its first two, then
/// stops: it never starts again from the beginning.
#[test]
fn a_truncated_gif_stops_after_the_frames_it_has() {
    let two = gif(2, 50);
    let three = gif(3, 50);
    // Same bytes up to the trailer of the shorter one.
    let cut = two.len() - 1 + (three.len() - two.len()) / 2;
    let mut frames = GifFrames::new(three[..cut].to_vec().into(), PictureUse::Viewer)
        .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(colours(&mut frames, 2), [0, 1]);
    assert!(frames.next_frame().is_err());
    let stream = GifFrames::stream(three[..cut].to_vec().into(), PictureUse::Viewer);
    let played: Vec<bool> = std::iter::from_fn(|| stream.next_frame())
        .map(|frame| frame.is_ok())
        .collect();
    assert_eq!(played, [true, true, false]);
}

/// A GIF of `width`×`height`, two frames.
fn sized_gif(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new_with_speed(&mut bytes, 30);
        for shade in [40, 200] {
            let image = RgbaImage::from_pixel(width, height, Rgba([shade, 0, 0, 255]));
            encoder
                .encode_frame(Frame::new(image))
                .unwrap_or_else(|error| panic!("{error}"));
        }
    }
    bytes
}

/// The announced sides say beforehand whether a GIF plays in the thread:
/// one that `plays` there does decode, frame after frame; a larger one
/// stays still (the viewer plays it).
#[test]
fn a_gif_plays_in_the_thread_only_within_its_bounds() {
    assert!(PictureUse::Thumbnail.plays(512, 512));
    assert!(!PictureUse::Thumbnail.plays(800, 600));
    assert!(!PictureUse::Thumbnail.plays(1_025, 10));
    assert!(PictureUse::Viewer.plays(800, 600));
    let mut frames = GifFrames::new(sized_gif(512, 512).into(), PictureUse::Thumbnail)
        .unwrap_or_else(|error| panic!("{error}"));
    for _ in 0..3 {
        assert!(frames.next_frame().is_ok());
    }
    assert!(PictureUse::Viewer.holds(8_192, 2_048));
    assert!(!PictureUse::Viewer.holds(8_193, 10));
    assert!(!PictureUse::Viewer.holds(8_192, 8_192));
}

#[test]
fn a_gif_without_a_readable_frame_fails() {
    let broken: Arc<[u8]> = Arc::from(&b"GIF89a\x08\x00\x06\x00"[..]);
    let opened = GifFrames::new(Arc::clone(&broken), PictureUse::Viewer);
    assert!(opened.is_err() || opened.is_ok_and(|mut frames| frames.next_frame().is_err()));
    let stream = GifFrames::stream(broken, PictureUse::Viewer);
    assert!(matches!(stream.next_frame(), Some(Err(_))));
    assert!(stream.next_frame().is_none());
}

#[test]
fn the_stream_hands_the_frames_over_in_order() {
    let stream = GifFrames::stream(gif(3, 50).into(), PictureUse::Thumbnail);
    let seen: Vec<usize> = (0..4)
        .map(|_| {
            let frame = stream
                .next_frame()
                .unwrap_or_else(|| panic!("frame expected"));
            colour(&frame.unwrap_or_else(|error| panic!("{error}")))
        })
        .collect();
    assert_eq!(seen, [0, 1, 2, 0]);
}

#[test]
fn a_frame_asking_for_no_delay_waits_100_ms() {
    let mut fast = GifFrames::new(gif(1, 0).into(), PictureUse::Thumbnail)
        .unwrap_or_else(|error| panic!("{error}"));
    let frame = fast.next_frame().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(frame_delay(&frame), Duration::from_millis(100));
    let mut slow = GifFrames::new(gif(1, 50).into(), PictureUse::Thumbnail)
        .unwrap_or_else(|error| panic!("{error}"));
    let frame = slow.next_frame().unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(frame_delay(&frame), Duration::from_millis(50));
}

/// The size of a GIF is bounded like that of any picture: a thumbnail
/// use refuses a canvas that a thumbnail cannot have.
#[test]
fn a_gif_beyond_its_use_is_refused() {
    let mut bytes = Vec::new();
    {
        let mut encoder = GifEncoder::new(&mut bytes);
        let image = RgbaImage::from_pixel(1_500, 2, Rgba([1, 2, 3, 255]));
        encoder
            .encode_frame(Frame::new(image))
            .unwrap_or_else(|error| panic!("{error}"));
    }
    let opened = GifFrames::new(bytes.into(), PictureUse::Thumbnail);
    assert!(opened.is_err() || opened.is_ok_and(|mut frames| frames.next_frame().is_err()));
}

/// The file's own canvas decides, whatever was announced: 512 × 513 is
/// refused for the thread before any frame is decoded, 512 × 512 plays.
#[test]
fn the_file_s_own_canvas_is_bounded() {
    let above = GifFrames::new(sized_gif(512, 513).into(), PictureUse::Thumbnail);
    assert!(matches!(above, Err(DisplayError::TooLarge)));
    assert!(GifFrames::new(sized_gif(512, 512).into(), PictureUse::Thumbnail).is_ok());
}
