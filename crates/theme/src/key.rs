//! Keys of the `[colors]` table.

use crate::color::Color;
use crate::schema::KeySpec;

/// A key of the `[colors]` table. A key added later goes at the end, in
/// `SPECS` too, with a new [`crate::FORMAT`] (F513).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorKey {
    /// Solid background of the window, under everything.
    Background,
    /// Panel laid on the background: columns, wide cards.
    Panel,
    /// Card in a panel or on the background.
    Card,
    /// Floating element: menu, modal window, tooltip.
    Raised,
    /// Input field, discreet button, chip.
    Field,
    /// Row under the pointer.
    Hover,
    /// Selected row, track of a switch that is off.
    Selected,
    /// Scrim under a modal window.
    Overlay,
    /// Thin stroke of panels and cards.
    Border,
    /// Stroke of a discreet button or of a field.
    BorderStrong,
    /// Rule between two rows of a list.
    Divider,
    /// Main text, titles.
    Text,
    /// Text of a message or of a row.
    Body,
    /// Secondary text.
    Secondary,
    /// Captions, dates.
    Muted,
    /// Discreet sign, like the "#" of a channel.
    Faint,
    /// Text of an empty field.
    Placeholder,
    /// Solid button, unread badge.
    Solid,
    /// Text on `solid`.
    OnSolid,
    /// Accent of the theme.
    Accent,
    /// Text on `accent`, knob of a switch that is on.
    OnAccent,
    /// Soft accent background: voice channel one is in.
    AccentSoft,
    /// Text on `accent_soft`.
    AccentInk,
    /// Accent text on the background.
    AccentText,
    /// Ring around who speaks.
    SpeakingRing,
    /// Ring around a priority speaker.
    PriorityRing,
    /// "Leave" button of the call.
    Leave,
    /// Text on `leave`.
    OnLeave,
    /// Stroke of the "Leave" button.
    LeaveBorder,
    /// Badge of the mentions.
    Mention,
    /// Text on `mention`.
    OnMention,
    /// Background of a mention in a message.
    MentionChip,
    /// Text of a mention in a message.
    MentionInk,
    /// Background of a message that mentions me.
    Mentioned,
    /// Background of the message a jump leads to.
    Target,
    /// Background of the code of a message.
    Code,
    /// Link of a message.
    Link,
    /// Hidden spoiler.
    Spoiler,
    /// Background of a revealed spoiler.
    SpoilerOpen,
    /// Badge: online, connected.
    Online,
    /// Text: in a call, connected.
    OnlineText,
    /// Badge: connecting, away.
    Pending,
    /// Background of a banner that waits.
    PendingSoft,
    /// Text that waits or warns.
    PendingInk,
    /// Background of an error or of a failure.
    Alert,
    /// Text on `alert`.
    OnAlert,
    /// Text of an error on the background.
    AlertText,
    /// Button that deletes, "do not disturb" badge.
    Danger,
    /// Text on `danger`.
    OnDanger,
    /// Text of an action that deletes.
    DangerText,
    /// Microphone or headset one has cut.
    SelfMuted,
    /// Selected text.
    Selection,
    /// Text on the black around a video.
    OnVideo,
    /// Knob of a switch that is off.
    KnobOff,
    /// Thin bar of the voice channel one is in.
    AccentEdge,
}

/// The keys, in the order of the documentation, with what the format says of
/// each: the only list there is.
const SPECS: [(ColorKey, KeySpec); 55] = [
    (ColorKey::Background, KeySpec::opaque("background")),
    (ColorKey::Panel, KeySpec::color("panel")),
    (ColorKey::Card, KeySpec::color("card")),
    (ColorKey::Raised, KeySpec::color("raised")),
    (ColorKey::Field, KeySpec::color("field")),
    (ColorKey::Hover, KeySpec::color("hover")),
    (ColorKey::Selected, KeySpec::color("selected")),
    (ColorKey::Overlay, KeySpec::color("overlay")),
    (ColorKey::Border, KeySpec::color("border")),
    (ColorKey::BorderStrong, KeySpec::color("border_strong")),
    (ColorKey::Divider, KeySpec::color("divider")),
    (ColorKey::Text, KeySpec::color("text")),
    (ColorKey::Body, KeySpec::color("body")),
    (ColorKey::Secondary, KeySpec::color("secondary")),
    (ColorKey::Muted, KeySpec::color("muted")),
    (ColorKey::Faint, KeySpec::color("faint")),
    (ColorKey::Placeholder, KeySpec::color("placeholder")),
    (ColorKey::Solid, KeySpec::color("solid")),
    (ColorKey::OnSolid, KeySpec::color("on_solid")),
    (ColorKey::Accent, KeySpec::color("accent")),
    (ColorKey::OnAccent, KeySpec::color("on_accent")),
    (ColorKey::AccentSoft, KeySpec::color("accent_soft")),
    (ColorKey::AccentInk, KeySpec::color("accent_ink")),
    (ColorKey::AccentText, KeySpec::color("accent_text")),
    (ColorKey::SpeakingRing, KeySpec::color("speaking_ring")),
    (ColorKey::PriorityRing, KeySpec::color("priority_ring")),
    (ColorKey::Leave, KeySpec::color("leave")),
    (ColorKey::OnLeave, KeySpec::color("on_leave")),
    (ColorKey::LeaveBorder, KeySpec::color("leave_border")),
    (ColorKey::Mention, KeySpec::color("mention")),
    (ColorKey::OnMention, KeySpec::color("on_mention")),
    (ColorKey::MentionChip, KeySpec::color("mention_chip")),
    (ColorKey::MentionInk, KeySpec::color("mention_ink")),
    (ColorKey::Mentioned, KeySpec::color("mentioned")),
    (ColorKey::Target, KeySpec::color("target")),
    (ColorKey::Code, KeySpec::color("code")),
    (ColorKey::Link, KeySpec::color("link")),
    (ColorKey::Spoiler, KeySpec::color("spoiler")),
    (ColorKey::SpoilerOpen, KeySpec::color("spoiler_open")),
    (ColorKey::Online, KeySpec::color("online")),
    (ColorKey::OnlineText, KeySpec::color("online_text")),
    (ColorKey::Pending, KeySpec::color("pending")),
    (ColorKey::PendingSoft, KeySpec::color("pending_soft")),
    (ColorKey::PendingInk, KeySpec::color("pending_ink")),
    (ColorKey::Alert, KeySpec::color("alert")),
    (ColorKey::OnAlert, KeySpec::color("on_alert")),
    (ColorKey::AlertText, KeySpec::color("alert_text")),
    (ColorKey::Danger, KeySpec::color("danger")),
    (ColorKey::OnDanger, KeySpec::color("on_danger")),
    (ColorKey::DangerText, KeySpec::color("danger_text")),
    (ColorKey::SelfMuted, KeySpec::color("self_muted")),
    (ColorKey::Selection, KeySpec::color("selection")),
    (ColorKey::OnVideo, KeySpec::color("on_video")),
    (ColorKey::KnobOff, KeySpec::color("knob_off")),
    (ColorKey::AccentEdge, KeySpec::color("accent_edge")),
];

impl ColorKey {
    /// All the keys, in the order of the documentation.
    pub const ALL: [Self; SPECS.len()] = {
        let mut keys = [Self::Background; SPECS.len()];
        let mut rank = 0;
        while rank < SPECS.len() {
            // `Colors` is indexed by the rank of the key.
            assert!(SPECS[rank].0 as usize == rank);
            keys[rank] = SPECS[rank].0;
            rank += 1;
        }
        keys
    };

    /// Its name in the file.
    pub const fn name(self) -> &'static str {
        self.spec().name
    }

    /// What the format says of it.
    pub(crate) const fn spec(self) -> KeySpec {
        SPECS[self as usize].1
    }
}

/// Color of each key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Colors([Color; ColorKey::ALL.len()]);

impl Colors {
    /// Color of a key.
    pub fn get(&self, key: ColorKey) -> Color {
        self.0[key as usize]
    }

    /// The colors, in the order of [`ColorKey::ALL`].
    pub(crate) fn new(colors: [Color; ColorKey::ALL.len()]) -> Self {
        Self(colors)
    }
}
