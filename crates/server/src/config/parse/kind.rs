//! Type of a channel and the settings that only a voice channel has.

use disvoice_protocol::{Bitrate, ChannelKind, ChannelType, PlaybackPolicy, SharePolicy};

use super::super::vocabulary as word;
use super::ParseError;
use super::fields::{Fields, convert};

/// A voice channel without bitrate takes the default bitrate, and without
/// right to share (F119), to send a webcam (F469) or to launch music or a
/// video (F541), "everyone". A text channel has none of the four.
pub(super) fn channel_kind(
    fields: &Fields,
    default_bitrate: Bitrate,
) -> Result<ChannelKind, ParseError> {
    let channel_type = fields.required(word::TYPE, convert::<ChannelType>)?;
    let bitrate = fields.optional(word::BITRATE, convert::<Bitrate>)?;
    let share = fields.optional(word::SHARE, convert::<SharePolicy>)?;
    let webcam = fields.optional(word::WEBCAM, convert::<SharePolicy>)?;
    let playback = fields.optional(word::PLAYBACK, convert::<PlaybackPolicy>)?;
    let refused = match channel_type {
        ChannelType::Voice => {
            return Ok(ChannelKind::Voice {
                bitrate: bitrate.unwrap_or(default_bitrate),
                share: share.unwrap_or_default(),
                webcam: webcam.unwrap_or_default(),
                playback: playback.unwrap_or_default(),
            });
        }
        ChannelType::Text => [
            (
                word::BITRATE,
                bitrate.is_some(),
                "un canal texte n'a pas de débit",
            ),
            (
                word::SHARE,
                share.is_some(),
                "un canal texte ne partage pas d'écran",
            ),
            (
                word::WEBCAM,
                webcam.is_some(),
                "un canal texte n'a pas de webcam",
            ),
            (
                word::PLAYBACK,
                playback.is_some(),
                "un canal texte ne joue ni musique ni vidéo",
            ),
        ],
    };
    match refused.into_iter().find(|(_, present, _)| *present) {
        Some((key, _, reason)) => Err(fields.invalid(key, reason)),
        None => Ok(ChannelKind::Text),
    }
}
