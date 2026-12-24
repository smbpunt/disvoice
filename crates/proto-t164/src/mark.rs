//! View mark (F474, protocol 12): one byte chosen by the viewer, written by
//! the server on every relayed picture and sound, in an RTP header
//! extension negotiated by the SDP like any other.

use str0m::rtp::{Extension, ExtensionSerializer, ExtensionValues};

/// URI of the extension in the SDP (`a=extmap`).
pub const MARK_URI: &str = "urn:disvoice:view-mark";

/// Free in `ExtensionMap::standard()` (1, 2, 3, 4, 10, 11 and 13 are taken)
/// and at most 14, so that the one-byte header form is kept.
pub const MARK_ID: u8 = 5;

/// Number of the view a picture or a sound was relayed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark(pub u8);

#[derive(Debug)]
struct MarkSerializer;

impl ExtensionSerializer for MarkSerializer {
    fn write_to(&self, buf: &mut [u8], values: &ExtensionValues) -> usize {
        match (values.user_values.get::<Mark>(), buf.first_mut()) {
            (Some(Mark(mark)), Some(byte)) => {
                *byte = *mark;
                1
            }
            // 0 byte: str0m leaves the extension out of this packet.
            _ => 0,
        }
    }

    fn parse_value(&self, buf: &[u8], values: &mut ExtensionValues) -> bool {
        let [mark] = buf else { return false };
        values.user_values.set(Mark(*mark));
        true
    }

    fn is_video(&self) -> bool {
        true
    }

    fn is_audio(&self) -> bool {
        true
    }
}

/// Extension to give to `RtcConfig::set_extension(MARK_ID, …)`, on both
/// sides.
pub fn mark_extension() -> Extension {
    Extension::with_serializer(MARK_URI, MarkSerializer)
}
