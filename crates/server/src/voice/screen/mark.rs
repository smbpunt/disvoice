//! Mark of a view, written on every picture and sound relayed to it: an RTP
//! header extension of one byte, negotiated in the SDP like any other. The
//! viewer drops what carries another mark than the one expected: a picture
//! of the previous video of the slot, still on its way, never shows under
//! the name of the next.

use disvoice_protocol::{VIEW_MARK_EXTENSION_ID, VIEW_MARK_EXTENSION_URI, ViewMark};
use str0m::RtcConfig;
use str0m::rtp::{Extension, ExtensionSerializer, ExtensionValues};

/// Offers the extension in the sessions of this configuration.
pub(super) fn with_marks(config: RtcConfig) -> RtcConfig {
    let extension = Extension::with_serializer(VIEW_MARK_EXTENSION_URI, MarkSerializer);
    config.set_extension(VIEW_MARK_EXTENSION_ID, extension)
}

/// Writes the `ViewMark` given to the writer of a track.
#[derive(Debug)]
struct MarkSerializer;

impl ExtensionSerializer for MarkSerializer {
    fn write_to(&self, buffer: &mut [u8], values: &ExtensionValues) -> usize {
        match (values.user_values.get::<ViewMark>(), buffer.first_mut()) {
            (Some(ViewMark(mark)), Some(byte)) => {
                *byte = *mark;
                1
            }
            // Nothing written: str0m leaves the extension out.
            (None, _) | (_, None) => 0,
        }
    }

    /// The server reads no mark: a sender has none to give.
    fn parse_value(&self, _: &[u8], _: &mut ExtensionValues) -> bool {
        false
    }

    fn is_video(&self) -> bool {
        true
    }

    fn is_audio(&self) -> bool {
        true
    }
}
