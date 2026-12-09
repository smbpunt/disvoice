//! Polices embarquées (F159, F190, F192) : Geist et Geist Mono,
//! publication 1.9.2 du dépôt https://github.com/vercel/geist-font
//! (fichiers TTF statiques), SIL Open Font License 1.1, texte dans
//! `assets/fonts/OFL.txt`. Geist en graisses 400, 500 et 600, celles
//! qu'utilise le thème, et en italique 400 (sans ce fichier, GPUI dessine
//! l'italique droit) ; Geist Mono en 400, pour le code des messages.
//! Embarquées dans le binaire par `include_bytes!` et données au système de
//! texte de GPUI au lancement : rien n'est lu sur le disque ni téléchargé.

use std::borrow::Cow;

use gpui::App;

/// Famille typographique de l'interface : graisses droites et italique.
pub(crate) const FAMILY: &str = "Geist";

/// Famille typographique du code des messages (F192).
pub(crate) const MONO_FAMILY: &str = "Geist Mono";

/// Fichiers TTF statiques de Geist droite, une graisse chacun.
const FILES: [&[u8]; 3] = [
    include_bytes!("../assets/fonts/geist-regular.ttf"),
    include_bytes!("../assets/fonts/geist-medium.ttf"),
    include_bytes!("../assets/fonts/geist-semibold.ttf"),
];

/// Geist italique, graisse 400 (F190).
const ITALIC: &[u8] = include_bytes!("../assets/fonts/geist-italic.ttf");

/// Geist Mono, graisse 400 (F192).
const MONO: &[u8] = include_bytes!("../assets/fonts/geist-mono-regular.ttf");

/// Donne les polices embarquées à GPUI. Refusées : l'interface garde la
/// police du système, et le refus est journalisé.
pub(crate) fn load(cx: &App) {
    let fonts = FILES
        .iter()
        .chain([&ITALIC, &MONO])
        .map(|bytes| Cow::Borrowed(*bytes))
        .collect();
    if let Err(error) = cx.text_system().add_fonts(fonts) {
        tracing::warn!("police Geist refusée, police du système à la place : {error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read16(bytes: &[u8], at: usize) -> Option<u16> {
        Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]))
    }

    /// Début d'une table de la police, d'après son répertoire.
    fn table(bytes: &[u8], tag: &[u8; 4]) -> Option<usize> {
        let tables = usize::from(read16(bytes, 4)?);
        (0..tables).find_map(|index| {
            let record = 12 + index * 16;
            (bytes.get(record..record + 4)? == tag).then(|| {
                let offset = bytes.get(record + 8..record + 12)?;
                Some(u32::from_be_bytes(offset.try_into().ok()?) as usize)
            })?
        })
    }

    /// Nom `id` de la table `name`, dans sa version Windows (plateforme 3,
    /// UTF-16 gros-boutiste).
    fn name(bytes: &[u8], id: u16) -> Option<String> {
        let start = table(bytes, b"name")?;
        let count = usize::from(read16(bytes, start + 2)?);
        let strings = start + usize::from(read16(bytes, start + 4)?);
        (0..count).find_map(|index| {
            let record = start + 6 + index * 12;
            let field = |at: usize| read16(bytes, record + at);
            if field(0)? != 3 || field(6)? != id {
                return None;
            }
            let at = strings + usize::from(field(10)?);
            let raw = bytes.get(at..at + usize::from(field(8)?))?;
            let units: Vec<u16> = raw
                .as_chunks::<2>()
                .0
                .iter()
                .map(|pair| u16::from_be_bytes(*pair))
                .collect();
            String::from_utf16(&units).ok()
        })
    }

    /// Chaque fichier est une police TrueType dont la famille typographique
    /// (nom 16, sinon nom 1) est celle que demande le thème, avec sa
    /// graisse dans la table `OS/2` (`usWeightClass`).
    #[test]
    fn embedded_files_are_the_three_geist_weights() {
        let weights: Vec<u16> = FILES
            .iter()
            .map(|bytes| {
                assert_eq!(&bytes[..4], &[0, 1, 0, 0], "en-tête TrueType");
                let family = name(bytes, 16).or_else(|| name(bytes, 1));
                assert_eq!(family.as_deref(), Some(FAMILY), "famille typographique");
                let os2 = table(bytes, b"OS/2").expect("table OS/2");
                read16(bytes, os2 + 4).expect("usWeightClass")
            })
            .collect();
        assert_eq!(weights, [400, 500, 600]);
    }

    /// Famille typographique (nom 16, sinon nom 1) et graisse d'un fichier.
    fn family_and_weight(bytes: &[u8]) -> (Option<String>, u16) {
        assert_eq!(&bytes[..4], &[0, 1, 0, 0], "en-tête TrueType");
        let family = name(bytes, 16).or_else(|| name(bytes, 1));
        let os2 = table(bytes, b"OS/2").expect("table OS/2");
        (family, read16(bytes, os2 + 4).expect("usWeightClass"))
    }

    /// F190, F192 : l'italique est Geist en 400, marquée italique
    /// (`fsSelection`, bit 0, de la table `OS/2`) ; le code est Geist Mono
    /// en 400, droite.
    #[test]
    fn italic_and_mono_files_are_the_expected_faces() {
        let italic_bit = |bytes: &[u8]| {
            let os2 = table(bytes, b"OS/2").expect("table OS/2");
            read16(bytes, os2 + 62).expect("fsSelection") & 1 == 1
        };
        assert_eq!(family_and_weight(ITALIC), (Some(FAMILY.to_owned()), 400));
        assert!(italic_bit(ITALIC));
        assert_eq!(family_and_weight(MONO), (Some(MONO_FAMILY.to_owned()), 400));
        assert!(!italic_bit(MONO));
    }
}
