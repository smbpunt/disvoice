//! Mark of a view, read on every picture and sound the server relays: an RTP
//! header extension of one byte ([`VIEW_MARK_EXTENSION_ID`]). What does not
//! carry the mark of the view its slot now has comes from the previous video
//! of the slot, still on its way: it never shows, nor is heard, under the
//! name of the next.

use disvoice_protocol::{VIEW_MARK_EXTENSION_ID, VIEW_MARK_EXTENSION_URI, ViewMark};
use str0m::RtcConfig;
use str0m::rtp::{Extension, ExtensionSerializer, ExtensionValues};

/// Offers the extension in the sessions of this configuration.
pub(super) fn with_marks(config: RtcConfig) -> RtcConfig {
    let extension = Extension::with_serializer(VIEW_MARK_EXTENSION_URI, MarkReader);
    config.set_extension(VIEW_MARK_EXTENSION_ID, extension)
}

/// Mark of what was received with these extensions.
pub(super) fn mark_of(values: &ExtensionValues) -> Option<ViewMark> {
    values.user_values.get::<ViewMark>().copied()
}

/// Puts the mark in the user values of what is received.
#[derive(Debug)]
struct MarkReader;

impl ExtensionSerializer for MarkReader {
    /// A sender has no mark to give: str0m leaves the extension out.
    fn write_to(&self, _: &mut [u8], _: &ExtensionValues) -> usize {
        0
    }

    fn parse_value(&self, buffer: &[u8], values: &mut ExtensionValues) -> bool {
        let Some(mark) = buffer.first() else {
            return false;
        };
        values.user_values.set(ViewMark(*mark));
        true
    }

    fn is_video(&self) -> bool {
        true
    }

    fn is_audio(&self) -> bool {
        true
    }
}
