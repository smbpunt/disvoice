//! Icons of what a voice channel plays (F527, F528), of the Lucide set like
//! those of [`crate::icons`], embedded the same way.

use disvoice_client_core::app::PlayingKind;

use crate::icons;

/// "Reprendre" and "Mettre en pause" for everyone.
pub(crate) const PLAY: &str = "playback/play.svg";
pub(crate) const PAUSE: &str = "playback/pause.svg";
/// "Suivant".
pub(crate) const NEXT: &str = "playback/skip-forward.svg";
/// "File d'attente".
pub(crate) const QUEUE: &str = "playback/list-music.svg";
const MUSIC: &str = "playback/music.svg";

/// Embedded files, by path.
pub(crate) const EMBEDDED: [(&str, &[u8]); 5] = [
    (PLAY, include_bytes!("../assets/icons/play.svg")),
    (PAUSE, include_bytes!("../assets/icons/pause.svg")),
    (NEXT, include_bytes!("../assets/icons/skip-forward.svg")),
    (QUEUE, include_bytes!("../assets/icons/list-music.svg")),
    (MUSIC, include_bytes!("../assets/icons/music.svg")),
];

/// Pictogram of music or of a video, for `gpui::svg`.
pub(crate) fn kind(kind: PlayingKind) -> &'static str {
    match kind {
        PlayingKind::Music => MUSIC,
        PlayingKind::Video => icons::VIDEO,
    }
}

#[cfg(test)]
mod tests {
    use gpui::AssetSource as _;

    use super::*;
    use crate::icons::Assets;

    /// F528: each is found, an SVG in the current colour, unlike the others.
    #[test]
    fn each_playback_icon_loads_and_is_its_own() {
        for (path, _) in EMBEDDED {
            let loaded = Assets.load(path).expect("loading").expect(path);
            let text = std::str::from_utf8(&loaded).expect("text");
            assert!(text.contains("viewBox=\"0 0 24 24\""), "{path}");
            assert!(text.contains("currentColor"), "{path}");
        }
        let mut drawings = EMBEDDED.map(|(_, bytes)| bytes).to_vec();
        drawings.sort_unstable();
        drawings.dedup();
        assert_eq!(drawings.len(), EMBEDDED.len());
        assert_ne!(kind(PlayingKind::Music), kind(PlayingKind::Video));
    }
}
