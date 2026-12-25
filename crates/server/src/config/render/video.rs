//! Limits of the videos at the root of the file (F125, F470, F472, F473).

use disvoice_protocol::VideoLimits;
use toml_edit::{Table, Value};

use super::super::vocabulary as word;
use super::blocks::{Style, set_field};
use super::{comments, integer};

/// Value of a field, comparable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Word(&'static str),
    Number(u64),
}

/// The six fields, in the order of the file: key, value, comment.
fn fields(limits: VideoLimits) -> [(&'static str, Written, &'static str); 6] {
    use Written::{Number, Word};
    let VideoLimits {
        share_definition,
        share_frame_rate,
        share_bitrate,
        webcam_definition,
        webcam_bitrate,
        webcams_per_channel,
    } = limits;
    [
        (
            word::SHARE_MAX_DEFINITION,
            Word(word::definition_word(share_definition.get())),
            comments::SHARE_MAX_DEFINITION,
        ),
        (
            word::SHARE_MAX_FRAME_RATE,
            Number(share_frame_rate.fps().into()),
            comments::SHARE_MAX_FRAME_RATE,
        ),
        (
            word::SHARE_MAX_BITRATE,
            Number(share_bitrate.kbps().into()),
            comments::SHARE_MAX_BITRATE,
        ),
        (
            word::WEBCAMS_PER_CHANNEL,
            Number(webcams_per_channel.get()),
            comments::WEBCAMS_PER_CHANNEL,
        ),
        (
            word::WEBCAM_MAX_DEFINITION,
            Word(word::definition_word(webcam_definition.get())),
            comments::WEBCAM_MAX_DEFINITION,
        ),
        (
            word::WEBCAM_MAX_BITRATE,
            Number(webcam_bitrate.get()),
            comments::WEBCAM_MAX_BITRATE,
        ),
    ]
}

fn write(root: &mut Table, (key, value, comment): (&str, Written, &str), style: Style) {
    let value = match value {
        Written::Word(word) => Value::from(word),
        Written::Number(number) => integer(number),
    };
    set_field(root, key, value, comment, style);
}

/// Writes the six limits.
pub(crate) fn apply_video_limits(root: &mut Table, limits: VideoLimits, style: Style) {
    for field in fields(limits) {
        write(root, field, style);
    }
}

/// Writes only the limits that change: another one, changed meanwhile in
/// the file or by a client, keeps its value (F81).
pub(crate) fn change_video_limits(
    root: &mut Table,
    (from, to): (VideoLimits, VideoLimits),
    style: Style,
) {
    for (old, new) in fields(from).into_iter().zip(fields(to)) {
        if old.1 != new.1 {
            write(root, new, style);
        }
    }
}
