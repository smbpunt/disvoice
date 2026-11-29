//! Nature d'un canal : débit d'un canal vocal (F26) et droit de partager
//! son écran (F119), refusés pour un canal texte.

use disvoice_protocol::{Bitrate, ChannelKind, ChannelType, SharePolicy};

use super::LayoutError;

/// Nature d'un nouveau canal (F11) : un canal vocal prend le débit par
/// défaut, et tout le monde peut y partager son écran (F119).
pub(super) fn new_channel_kind(channel_type: ChannelType, default_bitrate: Bitrate) -> ChannelKind {
    match channel_type {
        ChannelType::Voice => ChannelKind::Voice {
            bitrate: default_bitrate,
            share: SharePolicy::default(),
        },
        ChannelType::Text => ChannelKind::Text,
    }
}

/// Change le débit d'un canal vocal (F26) ; refusé pour un canal texte.
pub(super) fn with_bitrate(
    kind: ChannelKind,
    bitrate: Bitrate,
) -> Result<ChannelKind, LayoutError> {
    match kind {
        ChannelKind::Voice { share, .. } => Ok(ChannelKind::Voice { bitrate, share }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}

/// Change le droit de partager d'un canal vocal (F119) ; refusé pour un
/// canal texte.
pub(super) fn with_share(
    kind: ChannelKind,
    share: SharePolicy,
) -> Result<ChannelKind, LayoutError> {
    match kind {
        ChannelKind::Voice { bitrate, .. } => Ok(ChannelKind::Voice { bitrate, share }),
        ChannelKind::Text => Err(LayoutError::NotVoice),
    }
}
