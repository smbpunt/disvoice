//! Type of a channel in its block, with the settings that only a voice
//! channel has.

use disvoice_protocol::ChannelKind;
use toml_edit::{Table, Value};

use super::super::vocabulary as word;
use super::blocks::{Style, set_field};
use super::comments;

/// Writes the type, then the bitrate (F26) and the rights to share (F119), to
/// send a webcam (F469) and to launch music or a video (F541) of a voice
/// channel; a text channel has none of the four.
pub(super) fn apply_kind(table: &mut Table, kind: ChannelKind, style: Style) {
    let word = Value::from(word::channel_type_word(kind.channel_type()));
    set_field(table, word::TYPE, word, comments::CHANNEL_TYPE, style);
    match kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        } => {
            let kbps = Value::from(i64::from(bitrate.kbps()));
            set_field(table, word::BITRATE, kbps, comments::CHANNEL_BITRATE, style);
            let share = Value::from(word::share_word(share));
            set_field(table, word::SHARE, share, comments::CHANNEL_SHARE, style);
            let webcam = Value::from(word::share_word(webcam));
            set_field(table, word::WEBCAM, webcam, comments::CHANNEL_WEBCAM, style);
            let playback = Value::from(word::playback_word(playback));
            let comment = comments::CHANNEL_PLAYBACK;
            set_field(table, word::PLAYBACK, playback, comment, style);
        }
        ChannelKind::Text => {
            for key in [word::BITRATE, word::SHARE, word::WEBCAM, word::PLAYBACK] {
                table.remove(key);
            }
        }
    }
}
