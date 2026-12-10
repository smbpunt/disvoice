//! Theme colors, taken from the mockup (`docs/design/v1.4/`): each
//! light screen and its `*Sombre` counterpart give the pairs. The colors the
//! mockup does not show (danger, pending, scrim, hover, selection) are
//! chosen in the same spirit and marked "à valider par Bastien".

use disvoice_client_core::app::Appearance;
use disvoice_client_core::app::{Tint, base_color};
use gpui::{Hsla, Rgba};

/// Background and ink of a tint (F160).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TintColors {
    /// Background of the tile or avatar.
    pub(crate) fill: Hsla,
    /// Initials.
    pub(crate) ink: Hsla,
}

/// All the colors of a theme.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Colors {
    /// Solid window background, under the blobs (`#F6F5F2` / `#101115`).
    pub(crate) background: Hsla,
    /// Translucent panel laid on the background (columns, wide cards).
    pub(crate) panel: Hsla,
    /// Card in a panel or on the background.
    pub(crate) card: Hsla,
    /// Floating element: menu, modal window, tooltip, bar.
    pub(crate) raised: Hsla,
    /// Input field, discreet button, chip.
    pub(crate) field: Hsla,
    /// Row hover.
    pub(crate) hover: Hsla,
    /// Selected row (displayed channel, tab).
    pub(crate) selected: Hsla,
    /// Scrim under a modal window.
    pub(crate) overlay: Hsla,
    /// Thin stroke of panels and cards.
    pub(crate) border: Hsla,
    /// Stroke of a discreet button or a field.
    pub(crate) border_strong: Hsla,
    /// Rule between two rows of a list.
    pub(crate) divider: Hsla,
    /// Main text, titles.
    pub(crate) text: Hsla,
    /// Regular text of a message or a row.
    pub(crate) body: Hsla,
    /// Secondary text (paragraph under a title, inactive tab).
    pub(crate) secondary: Hsla,
    /// Muted text: captions, dates, second sentence of a title.
    pub(crate) muted: Hsla,
    /// Discreet sign ("#" of a channel).
    pub(crate) faint: Hsla,
    /// Placeholder of an empty field.
    pub(crate) placeholder: Hsla,
    /// Background of the solid button (almost black in light, almost white in
    /// dark) and of the unread badges.
    pub(crate) solid: Hsla,
    /// Text on `solid`.
    pub(crate) on_solid: Hsla,
    /// Coral accent `#E2552F`, fixed (F160).
    pub(crate) accent: Hsla,
    /// Text on the accent.
    pub(crate) on_accent: Hsla,
    /// Soft accent background (voice channel one is in).
    pub(crate) accent_soft: Hsla,
    /// Text on `accent_soft`.
    pub(crate) accent_ink: Hsla,
    /// Accent text on the background (hovered link, the one speaking, author).
    pub(crate) accent_text: Hsla,
    /// Background of the mentions badge.
    pub(crate) mention: Hsla,
    /// Text on `mention`.
    pub(crate) on_mention: Hsla,
    /// Background of a mention in a message (F112).
    pub(crate) mention_chip: Hsla,
    /// Text of a mention in a message.
    pub(crate) mention_ink: Hsla,
    /// Background of a message that mentions me (F115).
    pub(crate) mentioned: Hsla,
    /// Background of the message targeted by a jump (F214), until the next jump or
    /// the return to the latest messages.
    pub(crate) target: Hsla,
    /// Background of the code of a message, inline or block (F192).
    pub(crate) code: Hsla,
    /// Link of a message (F201), underlined.
    pub(crate) link: Hsla,
    /// Hidden spoiler (F193): background and cover, of the same color.
    pub(crate) spoiler: Hsla,
    /// Background of a revealed spoiler.
    pub(crate) spoiler_open: Hsla,
    /// Online, connected (badge).
    pub(crate) online: Hsla,
    /// Text "en vocal", "connecté".
    pub(crate) online_text: Hsla,
    /// Connection in progress (badge).
    pub(crate) pending: Hsla,
    /// Background of a pending banner (reconnection).
    pub(crate) pending_soft: Hsla,
    /// Pending or warning text.
    pub(crate) pending_ink: Hsla,
    /// Risky action, error (background).
    pub(crate) danger: Hsla,
    /// Text on `danger`.
    pub(crate) on_danger: Hsla,
    /// Error text on the background.
    pub(crate) danger_text: Hsla,
    /// Microphone or headset muted by the user themselves: coral of the
    /// `Appel` mockup (`#B23A17` / `#F08A68`, R5).
    pub(crate) self_muted: Hsla,
    /// Text selection.
    pub(crate) selection: Hsla,
    /// Background of a share image (bands around the video).
    pub(crate) video: Hsla,
    /// Text on `video` (waiting for the first frame).
    pub(crate) on_video: Hsla,
    /// Transparent: absent edge or background.
    pub(crate) transparent: Hsla,
    /// Color of the shadows, without its opacity.
    pub(crate) shadow: Rgba,
    /// The five tints, in the order of [`Tint::ALL`].
    pub(crate) tints: [TintColors; 5],
}

/// Light tints (background, ink), in the order of [`Tint::ALL`]: coral,
/// periwinkle, green, sand, purple.
const LIGHT_TINTS: [(u32, u32); 5] = [
    (0xFBE0D6, 0x8E2F13),
    (0xDDE3F8, 0x2E3C82),
    (0xDCEFE5, 0x1C5E43),
    (0xEFE6D3, 0x5E4716),
    (0xE9DCF5, 0x4B2D73),
];

/// Dark tints, same order.
const DARK_TINTS: [(u32, u32); 5] = [
    (0x3D231B, 0xF4A88E),
    (0x232C52, 0xB7C3F5),
    (0x1B3A2D, 0x8FD9B4),
    (0x3A3122, 0xE6CE97),
    (0x34264A, 0xD3BDF0),
];

impl Colors {
    /// Background and ink of a tint.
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

    /// Light theme (screens `Main`, `Calme`, `Serveurs`, `Appel`).
    pub(crate) fn light() -> Self {
        // Ink of the mockup, `rgba(21,22,26,a)`, and translucent white.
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

    /// Dark theme (`*Sombre` screens).
    pub(crate) fn dark() -> Self {
        // Translucent white for the strokes, panel `rgba(32,33,42,a)`.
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

/// Opaque color `0xRRGGBB`.
fn hex(color: u32) -> Hsla {
    rgba_of(color).into()
}

/// Color `0xRRGGBB` with opacity `a`.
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
