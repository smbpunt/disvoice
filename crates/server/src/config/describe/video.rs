//! Plain-language text of the limits of the videos (F125, F470, F472,
//! F473).

use disvoice_protocol::{VideoDefinition, VideoLimits};

use super::super::vocabulary::definition_word;

/// « passe la définition maximale d'un partage d'écran de 1440p à 720p, le
/// nombre de webcams par canal de 8 à 4 », the limits that change only.
pub(super) fn limits_text(from: VideoLimits, to: VideoLimits) -> String {
    let changed: Vec<String> = parts(from)
        .into_iter()
        .zip(parts(to))
        .filter(|((_, old, _), (_, new, _))| old != new)
        .map(|((what, old, _), (_, new, unit))| format!("{what} de {old} à {new}{unit}"))
        .collect();
    format!("passe {}", changed.join(", "))
}

/// Each limit: what it is, its value, its unit.
fn parts(limits: VideoLimits) -> [(&'static str, String, &'static str); 6] {
    let VideoLimits {
        share_definition,
        share_frame_rate,
        share_bitrate,
        webcam_definition,
        webcam_bitrate,
        webcams_per_channel,
    } = limits;
    let definition = |definition: VideoDefinition| definition_word(definition).to_owned();
    [
        (
            "la définition maximale d'un partage d'écran",
            definition(share_definition.get()),
            "",
        ),
        (
            "le rythme maximal d'un partage d'écran",
            share_frame_rate.fps().to_string(),
            " images par seconde",
        ),
        (
            "le débit maximal d'un partage d'écran",
            share_bitrate.kbps().to_string(),
            super::KBPS,
        ),
        (
            "le nombre maximal de webcams par canal",
            webcams_per_channel.to_string(),
            "",
        ),
        (
            "la définition maximale d'une webcam",
            definition(webcam_definition.get()),
            "",
        ),
        (
            "le débit maximal d'une webcam",
            webcam_bitrate.to_string(),
            super::KBPS,
        ),
    ]
}
