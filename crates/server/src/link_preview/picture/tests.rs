//! Tests of the pictures of the link previews (F386, F388, F411 to F414),
//! on pictures built in code (`test_pictures`): the bounds read before any
//! pixel, corrupt, truncated and mutated files, metadata and re-encoding,
//! and the decodings one at a time with their downloaded file erased.

mod bounds;
mod corrupt;
mod metadata;
mod worker;

use std::io::Cursor;

use disvoice_protocol::{MAX_PREVIEW_THUMBNAIL_PIXELS, MAX_THUMBNAIL_BYTES};
use image::RgbaImage;

use super::decode::{check, decode, reencode};
use super::{Encoded, MAX_PICTURE_BYTES, Output, PictureError, Usage};
use disvoice_protocol::MAX_PREVIEW_PICTURE_PIXELS;

/// The pictures drawn from `bytes`, as the worker draws them from a file.
fn run(bytes: &[u8], usage: Usage) -> Result<Output, PictureError> {
    let checked = check(Cursor::new(bytes.to_vec()))?;
    reencode(decode(checked)?, usage)
}

/// The header of `bytes` read and checked, no pixel decoded.
fn header(bytes: &[u8]) -> Result<(), PictureError> {
    check(Cursor::new(bytes.to_vec())).map(|_| ())
}

/// The thumbnail of a card drawn from `bytes`.
fn card(bytes: &[u8]) -> Result<Encoded, PictureError> {
    match run(bytes, Usage::Card)? {
        Output::Card(thumbnail) => Ok(thumbnail),
        Output::DirectLink { .. } => panic!("a card gives a thumbnail only"),
    }
}

/// The thumbnail and displayed picture of a direct link drawn from `bytes`.
fn direct(bytes: &[u8]) -> Result<(Encoded, Encoded), PictureError> {
    match run(bytes, Usage::DirectLink)? {
        Output::DirectLink { thumbnail, picture } => Ok((thumbnail, picture)),
        Output::Card(_) => panic!("a direct link gives two pictures"),
    }
}

/// The encoded pictures of an output.
fn encoded(output: &Output) -> Vec<&Encoded> {
    match output {
        Output::Card(thumbnail) => vec![thumbnail],
        Output::DirectLink { thumbnail, picture } => vec![thumbnail, picture],
    }
}

/// Is `encoded` within `side` pixels a side and `bytes`, and are its
/// announced sides those of its bytes?
fn within(encoded: &Encoded, side: u64, bytes: u64) -> bool {
    let (width, height) = (encoded.width.get(), encoded.height.get());
    let decoded = pixels(encoded);
    width <= side
        && height <= side
        && encoded.bytes.len() as u64 <= bytes
        && (u64::from(decoded.width()), u64::from(decoded.height())) == (width, height)
}

/// Are the pictures of `output` within the sizes of F388?
fn within_f388(output: &Output) -> bool {
    let thumbnail = |encoded| within(encoded, MAX_PREVIEW_THUMBNAIL_PIXELS, MAX_THUMBNAIL_BYTES);
    match output {
        Output::Card(encoded) => thumbnail(encoded),
        Output::DirectLink {
            thumbnail: small,
            picture,
        } => thumbnail(small) && within(picture, MAX_PREVIEW_PICTURE_PIXELS, MAX_PICTURE_BYTES),
    }
}

/// The pixels of a re-encoded picture.
fn pixels(encoded: &Encoded) -> RgbaImage {
    image::load_from_memory(&encoded.bytes).unwrap().to_rgba8()
}
