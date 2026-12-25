//! Colors of the interface, converted from the values of a theme (F493):
//! none is written here, except the two no theme sets (`video`,
//! `transparent`).

use disvoice_client_core::app::Tint;
use disvoice_theme::{Color, ColorKey};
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
    /// Solid window background, under the blobs.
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
    /// Background of the solid button and of the unread badges.
    pub(crate) solid: Hsla,
    /// Text on `solid`.
    pub(crate) on_solid: Hsla,
    /// Accent (F160).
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
    /// Microphone or headset muted by the user themselves (R5).
    pub(crate) self_muted: Hsla,
    /// Text selection.
    pub(crate) selection: Hsla,
    /// Background of a share image (bands around the video): black in every
    /// theme (F491).
    pub(crate) video: Hsla,
    /// Text on `video` (waiting for the first frame).
    pub(crate) on_video: Hsla,
    /// Transparent: absent edge or background.
    pub(crate) transparent: Hsla,
    /// The five tints: coral, periwinkle, green, sand, violet.
    pub(crate) tints: [TintColors; 5],
}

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

    /// Colors of a theme.
    pub(super) fn new(theme: &disvoice_theme::Theme) -> Self {
        let color = |key| hsla(theme.colors.get(key));
        Self {
            background: color(ColorKey::Background),
            panel: color(ColorKey::Panel),
            card: color(ColorKey::Card),
            raised: color(ColorKey::Raised),
            field: color(ColorKey::Field),
            hover: color(ColorKey::Hover),
            selected: color(ColorKey::Selected),
            overlay: color(ColorKey::Overlay),
            border: color(ColorKey::Border),
            border_strong: color(ColorKey::BorderStrong),
            divider: color(ColorKey::Divider),
            text: color(ColorKey::Text),
            body: color(ColorKey::Body),
            secondary: color(ColorKey::Secondary),
            muted: color(ColorKey::Muted),
            faint: color(ColorKey::Faint),
            placeholder: color(ColorKey::Placeholder),
            solid: color(ColorKey::Solid),
            on_solid: color(ColorKey::OnSolid),
            accent: color(ColorKey::Accent),
            on_accent: color(ColorKey::OnAccent),
            accent_soft: color(ColorKey::AccentSoft),
            accent_ink: color(ColorKey::AccentInk),
            accent_text: color(ColorKey::AccentText),
            mention: color(ColorKey::Mention),
            on_mention: color(ColorKey::OnMention),
            mention_chip: color(ColorKey::MentionChip),
            mention_ink: color(ColorKey::MentionInk),
            mentioned: color(ColorKey::Mentioned),
            target: color(ColorKey::Target),
            code: color(ColorKey::Code),
            link: color(ColorKey::Link),
            spoiler: color(ColorKey::Spoiler),
            spoiler_open: color(ColorKey::SpoilerOpen),
            online: color(ColorKey::Online),
            online_text: color(ColorKey::OnlineText),
            pending: color(ColorKey::Pending),
            pending_soft: color(ColorKey::PendingSoft),
            pending_ink: color(ColorKey::PendingInk),
            danger: color(ColorKey::Danger),
            on_danger: color(ColorKey::OnDanger),
            danger_text: color(ColorKey::DangerText),
            self_muted: color(ColorKey::SelfMuted),
            selection: color(ColorKey::Selection),
            video: gpui::black(),
            on_video: color(ColorKey::OnVideo),
            transparent: gpui::transparent_black(),
            tints: theme.avatars.named().map(|(_, avatar)| TintColors {
                fill: hsla(Color::opaque(avatar.fill)),
                ink: hsla(Color::opaque(avatar.ink)),
            }),
        }
    }
}

/// GPUI color of a theme color. The components and the opacity are divided
/// here and nowhere else: `72%` gives exactly `0.72` (F493).
pub(super) fn hsla(color: Color) -> Hsla {
    let [r, g, b] = color
        .rgb
        .components()
        .map(|component| f32::from(component) / 255.0);
    let a = color.opacity.fraction();
    Rgba { r, g, b, a }.into()
}
