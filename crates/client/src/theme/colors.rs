//! Colors of the interface, converted from the values of a theme (F493):
//! none is written here, except the two no theme sets (`video`,
//! `transparent`).

use disvoice_client_core::app::{NamedColor, Tint};
use disvoice_theme::{Color, ColorKey, ImageTones, RoleColors};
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
    /// Accent text on the background (hovered link, the one speaking).
    pub(crate) accent_text: Hsla,
    /// Thin bar of the voice channel one is in.
    pub(crate) accent_edge: Hsla,
    /// Ring around who speaks (F25).
    pub(crate) speaking_ring: Hsla,
    /// Ring around a priority speaker (F439).
    pub(crate) priority_ring: Hsla,
    /// "Leave" button of the call.
    pub(crate) leave: Hsla,
    /// Text on `leave`.
    pub(crate) on_leave: Hsla,
    /// Stroke of the "Leave" button.
    pub(crate) leave_border: Hsla,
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
    /// Error, failure, lack of room (background): never what deletes (F491).
    pub(crate) alert: Hsla,
    /// Text on `alert`.
    pub(crate) on_alert: Hsla,
    /// Error text on the background.
    pub(crate) alert_text: Hsla,
    /// Action that deletes or bans, "do not disturb" badge: never an error.
    pub(crate) danger: Hsla,
    /// Text on `danger`.
    pub(crate) on_danger: Hsla,
    /// Text of an action that deletes.
    pub(crate) danger_text: Hsla,
    /// Microphone or headset muted by the user themselves (R5).
    pub(crate) self_muted: Hsla,
    /// Knob of a switch that is off; that of one that is on is `on_accent`.
    pub(crate) knob_off: Hsla,
    /// Text selection.
    pub(crate) selection: Hsla,
    /// Background of a share image (bands around the video): black in every
    /// theme (F491).
    pub(crate) video: Hsla,
    /// Text on `video` (waiting for the first frame).
    pub(crate) on_video: Hsla,
    /// Transparent: absent edge or background.
    pub(crate) transparent: Hsla,
    /// The five tints of the initials: coral, periwinkle, green, sand, violet.
    pub(crate) tints: [TintColors; 5],
    /// The five colors of the folders, in the same order.
    pub(crate) folders: [Hsla; 5],
    /// The nine colors of the roles, worked out once for the theme (F617).
    roles: RoleColors<Hsla>,
}

impl Colors {
    /// Background and ink of a tint.
    pub(crate) fn tint(&self, tint: Tint) -> TintColors {
        self.tints[rank(tint)]
    }

    /// Color of a folder (F176).
    pub(crate) fn folder(&self, tint: Tint) -> Hsla {
        self.folders[rank(tint)]
    }

    /// Color of a role (F592): that of its dot and of the nicknames.
    pub(crate) fn named(&self, color: NamedColor) -> Hsla {
        match color {
            NamedColor::White => self.roles.white,
            NamedColor::Blue => self.roles.blue,
            NamedColor::Green => self.roles.green,
            NamedColor::Violet => self.roles.violet,
            NamedColor::Pink => self.roles.pink,
            NamedColor::Orange => self.roles.orange,
            NamedColor::Turquoise => self.roles.turquoise,
            NamedColor::Yellow => self.roles.yellow,
            NamedColor::Gray => self.roles.gray,
        }
    }

    /// Color of a nickname (F617): that of the role it shows, or that of the
    /// text when the server told none.
    pub(crate) fn nickname(&self, role: Option<NamedColor>) -> Hsla {
        role.map_or(self.text, |color| self.named(color))
    }

    /// Colors of a theme, over these tones of its background image.
    pub(super) fn new(theme: &disvoice_theme::Theme, image: Option<ImageTones>) -> Self {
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
            accent_edge: color(ColorKey::AccentEdge),
            speaking_ring: color(ColorKey::SpeakingRing),
            priority_ring: color(ColorKey::PriorityRing),
            leave: color(ColorKey::Leave),
            on_leave: color(ColorKey::OnLeave),
            leave_border: color(ColorKey::LeaveBorder),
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
            alert: color(ColorKey::Alert),
            on_alert: color(ColorKey::OnAlert),
            alert_text: color(ColorKey::AlertText),
            danger: color(ColorKey::Danger),
            on_danger: color(ColorKey::OnDanger),
            danger_text: color(ColorKey::DangerText),
            self_muted: color(ColorKey::SelfMuted),
            knob_off: color(ColorKey::KnobOff),
            selection: color(ColorKey::Selection),
            video: gpui::black(),
            on_video: color(ColorKey::OnVideo),
            transparent: gpui::transparent_black(),
            tints: theme.avatars.named().map(|(_, avatar)| TintColors {
                fill: hsla(Color::opaque(avatar.fill)),
                ink: hsla(Color::opaque(avatar.ink)),
            }),
            folders: theme
                .folders
                .named()
                .map(|(_, folder)| hsla(Color::opaque(folder))),
            roles: theme
                .role_colors(image)
                .map(|role| hsla(Color::opaque(role))),
        }
    }
}

/// Place of a tint in the tables of a theme.
fn rank(tint: Tint) -> usize {
    match tint {
        Tint::Coral => 0,
        Tint::Periwinkle => 1,
        Tint::Green => 2,
        Tint::Sand => 3,
        Tint::Violet => 4,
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

#[cfg(test)]
mod tests {
    use disvoice_theme::BuiltIn;

    use super::*;

    /// F592: the nine colours are told apart in each theme of the application.
    #[test]
    fn the_nine_colours_are_different() {
        for built_in in BuiltIn::ALL {
            let colors = Colors::new(&built_in.theme().unwrap(), None);
            let mut close = Vec::new();
            for (rank, one) in NamedColor::ALL.into_iter().enumerate() {
                for other in &NamedColor::ALL[rank + 1..] {
                    let [a, b] = [one, *other].map(|name| Rgba::from(colors.named(name)));
                    let apart = (a.r - b.r).abs() + (a.g - b.g).abs() + (a.b - b.b).abs();
                    if apart < 0.1 {
                        close.push((one, *other, apart));
                    }
                }
            }
            assert!(close.is_empty(), "{built_in:?}: {close:?}");
        }
    }

    /// F616, F617: a nickname, the dot of a pill and the choice of a color
    /// draw the same one; without a known role, that of the text.
    #[test]
    fn a_nickname_has_the_color_of_the_dot_of_its_role() {
        for built_in in BuiltIn::ALL {
            let values = built_in.theme().unwrap();
            let colors = Colors::new(&values, None);
            for name in NamedColor::ALL {
                assert_eq!(colors.nickname(Some(name)), colors.named(name));
            }
            assert_eq!(colors.nickname(None), colors.text);
            let blue = hsla(Color::opaque(values.role_colors(None).blue));
            assert_eq!(colors.named(NamedColor::Blue), blue);
        }
    }
}
