//! RTP extensions of the test clients. Mark of a view, as a client reads it: written here apart from the server,
//! from `docs/PROTOCOL.md`.

use disvoice_protocol::{VIEW_MARK_EXTENSION_ID, VIEW_MARK_EXTENSION_URI, ViewMark};
use str0m::RtcConfig;
use str0m::rtp::{Extension, ExtensionMap, ExtensionSerializer, ExtensionValues};

/// Offers the extension in the sessions of this configuration.
pub(super) fn with_marks(config: RtcConfig) -> RtcConfig {
    let extension = Extension::with_serializer(VIEW_MARK_EXTENSION_URI, MarkReader);
    config.set_extension(VIEW_MARK_EXTENSION_ID, extension)
}

/// Does not offer the reports from which the server estimates a link.
pub(super) fn without_reports(config: RtcConfig) -> RtcConfig {
    let mut kept = ExtensionMap::empty();
    for (id, extension) in ExtensionMap::standard().iter() {
        if *extension != Extension::TransportSequenceNumber {
            kept.set(id, extension.clone());
        }
    }
    config.set_extension_map(kept)
}

#[derive(Debug)]
struct MarkReader;

impl ExtensionSerializer for MarkReader {
    /// A client gives no mark to what it sends.
    fn write_to(&self, _: &mut [u8], _: &ExtensionValues) -> usize {
        0
    }

    fn parse_value(&self, buffer: &[u8], values: &mut ExtensionValues) -> bool {
        let [mark] = buffer else { return false };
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
