//! Couleurs du thème, relevées sur la maquette (`docs/design/v1.4/`) : chaque
//! écran clair et son `*Sombre` donnent les couples. Les couleurs que la
//! maquette ne montre pas (danger, attente, voile, survol, sélection) sont
//! choisies dans le même esprit et notées « à valider par Bastien ».

use disvoice_client_core::app::Appearance;
use disvoice_client_core::app::{Tint, base_color};
use gpui::{Hsla, Rgba};

/// Fond et encre d'une teinte (F160).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TintColors {
    /// Fond de la tuile ou de l'avatar.
    pub(crate) fill: Hsla,
    /// Initiales.
    pub(crate) ink: Hsla,
}

/// Toutes les couleurs d'un thème.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Colors {
    /// Fond uni de la fenêtre, sous les taches (`#F6F5F2` / `#101115`).
    pub(crate) background: Hsla,
    /// Panneau translucide posé sur le fond (colonnes, cartes larges).
    pub(crate) panel: Hsla,
    /// Carte dans un panneau ou sur le fond.
    pub(crate) card: Hsla,
    /// Élément qui flotte : menu, fenêtre bloquante, infobulle, barre.
    pub(crate) raised: Hsla,
    /// Champ de saisie, bouton discret, puce.
    pub(crate) field: Hsla,
    /// Survol d'une ligne.
    pub(crate) hover: Hsla,
    /// Ligne choisie (canal affiché, onglet).
    pub(crate) selected: Hsla,
    /// Voile sous une fenêtre bloquante.
    pub(crate) overlay: Hsla,
    /// Trait fin des panneaux et des cartes.
    pub(crate) border: Hsla,
    /// Trait d'un bouton discret ou d'un champ.
    pub(crate) border_strong: Hsla,
    /// Filet entre deux lignes d'une liste.
    pub(crate) divider: Hsla,
    /// Texte principal, titres.
    pub(crate) text: Hsla,
    /// Texte courant d'un message ou d'une ligne.
    pub(crate) body: Hsla,
    /// Texte secondaire (paragraphe sous un titre, onglet inactif).
    pub(crate) secondary: Hsla,
    /// Texte atténué : légendes, dates, seconde phrase d'un titre.
    pub(crate) muted: Hsla,
    /// Signe discret (« # » d'un canal).
    pub(crate) faint: Hsla,
    /// Invite d'un champ vide.
    pub(crate) placeholder: Hsla,
    /// Fond du bouton plein (presque noir en clair, presque blanc en
    /// sombre) et des pastilles de non-lus.
    pub(crate) solid: Hsla,
    /// Texte sur `solid`.
    pub(crate) on_solid: Hsla,
    /// Accent corail `#E2552F`, fixe (F160).
    pub(crate) accent: Hsla,
    /// Texte sur l'accent.
    pub(crate) on_accent: Hsla,
    /// Fond doux de l'accent (salon vocal où l'on est).
    pub(crate) accent_soft: Hsla,
    /// Texte sur `accent_soft`.
    pub(crate) accent_ink: Hsla,
    /// Texte d'accent sur le fond (lien survolé, celui qui parle, auteur).
    pub(crate) accent_text: Hsla,
    /// Fond de la pastille des mentions.
    pub(crate) mention: Hsla,
    /// Texte sur `mention`.
    pub(crate) on_mention: Hsla,
    /// Fond d'une mention dans un message (F112).
    pub(crate) mention_chip: Hsla,
    /// Texte d'une mention dans un message.
    pub(crate) mention_ink: Hsla,
    /// Fond d'un message qui me mentionne (F115).
    pub(crate) mentioned: Hsla,
    /// Fond du message visé par un saut (F214), jusqu'au saut suivant ou
    /// au retour aux derniers messages.
    pub(crate) target: Hsla,
    /// Fond du code d'un message, en ligne ou en bloc (F192).
    pub(crate) code: Hsla,
    /// Lien d'un message (F201), souligné.
    pub(crate) link: Hsla,
    /// Spoiler masqué (F193) : fond et cache, de la même couleur.
    pub(crate) spoiler: Hsla,
    /// Fond d'un spoiler révélé.
    pub(crate) spoiler_open: Hsla,
    /// En ligne, connecté (pastille).
    pub(crate) online: Hsla,
    /// Texte « en vocal », « connecté ».
    pub(crate) online_text: Hsla,
    /// Connexion en cours (pastille).
    pub(crate) pending: Hsla,
    /// Fond d'un bandeau d'attente (reconnexion).
    pub(crate) pending_soft: Hsla,
    /// Texte d'attente ou d'avertissement.
    pub(crate) pending_ink: Hsla,
    /// Action risquée, erreur (fond).
    pub(crate) danger: Hsla,
    /// Texte sur `danger`.
    pub(crate) on_danger: Hsla,
    /// Texte d'erreur sur le fond.
    pub(crate) danger_text: Hsla,
    /// Micro ou casque coupé par l'utilisateur lui-même : corail de la
    /// maquette `Appel` (`#B23A17` / `#F08A68`, R5).
    pub(crate) self_muted: Hsla,
    /// Sélection de texte.
    pub(crate) selection: Hsla,
    /// Fond d'une image de partage (bandes autour de la vidéo).
    pub(crate) video: Hsla,
    /// Texte sur `video` (attente de la première image).
    pub(crate) on_video: Hsla,
    /// Transparent : bord ou fond absent.
    pub(crate) transparent: Hsla,
    /// Couleur des ombres, sans son opacité.
    pub(crate) shadow: Rgba,
    /// Les cinq teintes, dans l'ordre de [`Tint::ALL`].
    pub(crate) tints: [TintColors; 5],
}

/// Teintes claires (fond, encre), dans l'ordre de [`Tint::ALL`] : corail,
/// pervenche, vert, sable, violet.
const LIGHT_TINTS: [(u32, u32); 5] = [
    (0xFBE0D6, 0x8E2F13),
    (0xDDE3F8, 0x2E3C82),
    (0xDCEFE5, 0x1C5E43),
    (0xEFE6D3, 0x5E4716),
    (0xE9DCF5, 0x4B2D73),
];

/// Teintes sombres, même ordre.
const DARK_TINTS: [(u32, u32); 5] = [
    (0x3D231B, 0xF4A88E),
    (0x232C52, 0xB7C3F5),
    (0x1B3A2D, 0x8FD9B4),
    (0x3A3122, 0xE6CE97),
    (0x34264A, 0xD3BDF0),
];

impl Colors {
    /// Fond et encre d'une teinte.
    pub(crate) fn tint(&self, tint: Tint) -> TintColors {
        let index = match tint {
            Tint::Coral => 0,
            Tint::Periwinkle => 1,
            Tint::Green => 2,
            Tint::Sand => 3,
            Tint::Violet => 4,
        };
        self.tints[index]
    }

    /// Thème clair (écrans `Main`, `Calme`, `Serveurs`, `Appel`).
    pub(crate) fn light() -> Self {
        // Encre de la maquette, `rgba(21,22,26,a)`, et blanc translucide.
        let ink = |a| alpha(0x15161A, a);
        let white = |a| alpha(0xFFFFFF, a);
        Self {
            background: hex(base_color(Appearance::Light)),
            panel: white(0.72),
            card: white(0.78),
            raised: white(0.9),
            field: white(0.7),
            hover: ink(0.05),
            selected: ink(0.08),
            overlay: ink(0.32),
            border: ink(0.07),
            border_strong: ink(0.12),
            divider: ink(0.06),
            text: hex(0x15161A),
            body: hex(0x2A2D38),
            secondary: hex(0x3F4355),
            muted: hex(0x5A5F73),
            faint: hex(0x8A8FA3),
            placeholder: hex(0x7E8396),
            solid: hex(0x15161A),
            on_solid: hex(0xFFFFFF),
            accent: hex(0xE2552F),
            on_accent: hex(0xFFFFFF),
            accent_soft: hex(0xFCEDE7),
            accent_ink: hex(0x8E2F13),
            accent_text: hex(0xB23A17),
            mention: hex(0xC9431F),
            on_mention: hex(0xFFFFFF),
            mention_chip: hex(0xDDE3F8),
            mention_ink: hex(0x2E3C82),
            mentioned: alpha(0xE2552F, 0.08),
            target: alpha(0x2E3C82, 0.1),
            code: ink(0.06),
            link: hex(0xB23A17),
            spoiler: hex(0xC9CBD3),
            spoiler_open: ink(0.07),
            online: hex(0x2E9E6B),
            online_text: hex(0x1C6B49),
            pending: hex(0xC98A1B),
            pending_soft: hex(0xEFE6D3),
            pending_ink: hex(0x5E4716),
            danger: hex(0xC2362C),
            on_danger: hex(0xFFFFFF),
            danger_text: hex(0xB3261E),
            self_muted: hex(0xB23A17),
            selection: alpha(0xE2552F, 0.25),
            video: hex(0x000000),
            on_video: hex(0xC3C6D2),
            transparent: alpha(0x000000, 0.0),
            shadow: rgba_of(0x3C325A),
            tints: LIGHT_TINTS.map(tint),
        }
    }

    /// Thème sombre (écrans `*Sombre`).
    pub(crate) fn dark() -> Self {
        // Blanc translucide pour les traits, panneau `rgba(32,33,42,a)`.
        let light = |a| alpha(0xFFFFFF, a);
        let panel = |a| alpha(0x20212A, a);
        Self {
            background: hex(base_color(Appearance::Dark)),
            panel: panel(0.72),
            card: panel(0.78),
            raised: panel(0.94),
            field: panel(0.7),
            hover: light(0.06),
            selected: light(0.1),
            overlay: alpha(0x000000, 0.55),
            border: light(0.07),
            border_strong: light(0.12),
            divider: light(0.06),
            text: hex(0xF2F1EE),
            body: hex(0xDADCE4),
            secondary: hex(0xC3C6D2),
            muted: hex(0xA3A7B8),
            faint: hex(0x80859A),
            placeholder: hex(0x6F7488),
            solid: hex(0xF2F1EE),
            on_solid: hex(0x15161A),
            accent: hex(0xE2552F),
            on_accent: hex(0xFFFFFF),
            accent_soft: hex(0x3A2019),
            accent_ink: hex(0xF4A88E),
            accent_text: hex(0xF08A68),
            mention: hex(0xC9431F),
            on_mention: hex(0xFFFFFF),
            mention_chip: hex(0x232C52),
            mention_ink: hex(0xB7C3F5),
            mentioned: alpha(0xE2552F, 0.14),
            target: alpha(0xB7C3F5, 0.14),
            code: light(0.08),
            link: hex(0xF08A68),
            spoiler: hex(0x3A3D4A),
            spoiler_open: light(0.08),
            online: hex(0x2E9E6B),
            online_text: hex(0x7FD3A8),
            pending: hex(0xD9A23A),
            pending_soft: hex(0x3A3122),
            pending_ink: hex(0xE6CE97),
            danger: hex(0xC2362C),
            on_danger: hex(0xFFFFFF),
            danger_text: hex(0xF2877E),
            self_muted: hex(0xF08A68),
            selection: alpha(0xE2552F, 0.35),
            video: hex(0x000000),
            on_video: hex(0xC3C6D2),
            transparent: alpha(0x000000, 0.0),
            shadow: rgba_of(0x000000),
            tints: DARK_TINTS.map(tint),
        }
    }
}

/// Couleur opaque `0xRRGGBB`.
fn hex(color: u32) -> Hsla {
    rgba_of(color).into()
}

/// Couleur `0xRRGGBB` d'opacité `a`.
fn alpha(color: u32, a: f32) -> Hsla {
    Rgba {
        a,
        ..rgba_of(color)
    }
    .into()
}

fn rgba_of(color: u32) -> Rgba {
    let [_, r, g, b] = color.to_be_bytes().map(|byte| f32::from(byte) / 255.0);
    Rgba { r, g, b, a: 1.0 }
}

fn tint((fill, ink): (u32, u32)) -> TintColors {
    TintColors {
        fill: hex(fill),
        ink: hex(ink),
    }
}
