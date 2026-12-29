//! Every text of the client and what it is read on, listed view by view.

use crate::color::{Color, Rgb};
use crate::key::ColorKey as Key;
use crate::theme::Theme;

use super::shadows;

/// What is asked of a pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Role {
    /// Text: 4.5:1.
    Text,
    /// Ring, badge, knob, mark: 3:1. Only asked of the themes of Disvoice.
    Mark,
}

/// A color and what is under it, from the backdrop up.
#[derive(Debug, Clone)]
pub(super) struct Pair {
    pub(super) role: Role,
    pub(super) ink_key: String,
    pub(super) ink: Color,
    /// Path of the last layer.
    pub(super) on: String,
    pub(super) layers: Vec<Color>,
}

/// Black around a video, which no theme changes.
const VIDEO: Color = Color::opaque(Rgb::new(0, 0, 0));

/// Surfaces that carry texts; a modal window has the scrim under it.
const SURFACES: &[&[Key]] = &[
    &[],
    &[Key::Panel],
    &[Key::Card],
    &[Key::Panel, Key::Card],
    &[Key::Raised],
    &[Key::Panel, Key::Raised],
    &[Key::Overlay, Key::Raised],
    &[Key::Panel, Key::Overlay, Key::Raised],
];

/// Texts met on all the surfaces, in their fields and on their rows.
pub(super) const TEXTS: &[Key] = &[
    Key::Text,
    Key::Body,
    Key::Secondary,
    Key::Muted,
    Key::Faint,
    Key::AccentText,
    Key::Link,
    Key::OnlineText,
    Key::PendingInk,
    Key::AlertText,
    Key::DangerText,
    Key::SelfMuted,
];

/// What a surface carries besides plain text: a last layer and its texts.
const ON_SURFACES: &[(&[Key], &[Key])] = &[
    (TEXTS, &[]),
    (TEXTS, &[Key::Field]),
    (&[Key::Placeholder], &[Key::Field]),
    (&[Key::Text], &[Key::Field, Key::Selection]),
    (&[Key::AccentInk], &[Key::AccentSoft]),
    (&[Key::PendingInk], &[Key::PendingSoft]),
    (&[Key::OnSolid], &[Key::Solid]),
    (&[Key::OnAccent], &[Key::Accent]),
    (&[Key::OnMention], &[Key::Mention]),
    (&[Key::OnLeave], &[Key::Leave]),
    (&[Key::OnAlert], &[Key::Alert]),
    (&[Key::OnDanger], &[Key::Danger]),
];

/// Layers a message can have under it, on a panel: none, the pointer, being
/// edited, naming me, reached by a jump.
const MESSAGES: &[&[Key]] = &[
    &[Key::Panel],
    &[Key::Panel, Key::Hover],
    &[Key::Panel, Key::Selected],
    &[Key::Panel, Key::Mentioned],
    &[Key::Panel, Key::Target],
    // Its excerpt in a menu.
    &[Key::Raised],
    &[Key::Raised, Key::Hover],
];

/// What a message carries.
const ON_MESSAGES: &[(&[Key], &[Key])] = &[
    (TEXTS, &[]),
    (MESSAGE, &[Key::Code]),
    (MESSAGE, &[Key::SpoilerOpen]),
    (&[Key::Link], &[Key::SpoilerOpen]),
    (&[Key::MentionInk], &[Key::MentionChip]),
    (&[Key::AccentInk], &[Key::AccentSoft]),
];

const MESSAGE: &[Key] = &[Key::Text, Key::Body, Key::Secondary];

/// Selected text of a message (F560), all of it in the main ink: the
/// selection is laid on what the text already has under it.
const SELECTED: &[&[Key]] = &[
    &[Key::Selection],
    &[Key::Code, Key::Selection],
    &[Key::SpoilerOpen, Key::Selection],
    &[Key::MentionChip, Key::Selection],
];

/// Texts met in one place only.
const TEXTS_IN_PLACE: &[(&[Key], &[Key])] = &[
    // Rows of cards and of menus.
    (TEXTS, &[Key::Card, Key::Hover]),
    (TEXTS, &[Key::Panel, Key::Card, Key::Hover]),
    (TEXTS, &[Key::Raised, Key::Selected]),
    (TEXTS, &[Key::Overlay, Key::Raised, Key::Hover]),
    (TEXTS, &[Key::Overlay, Key::Raised, Key::Selected]),
    // Buttons of the top bar.
    (
        &[Key::Text, Key::Body, Key::Secondary, Key::Muted],
        &[Key::Hover],
    ),
    // Row of the voice channel one is in: link to its chat, number of
    // people, crossed bell.
    (
        &[Key::Secondary, Key::Muted, Key::Faint],
        &[Key::Panel, Key::AccentSoft],
    ),
    // The same row under the pointer.
    (&[Key::AccentInk], &[Key::Panel, Key::Hover]),
    // Bar of the image viewer.
    (&[Key::OnVideo], &[Key::Overlay]),
    (&[Key::OnVideo], &[Key::Panel, Key::Overlay]),
];

/// Places of the badges; on a row under the pointer or selected, their edge
/// is the background.
const BADGE_PLACES: &[&[Key]] = &[
    &[],
    &[Key::Background],
    &[Key::Panel],
    &[Key::Card],
    &[Key::Raised],
];

const BADGES: &[Key] = &[Key::Online, Key::Pending, Key::Alert, Key::Danger];

/// Places of the rings and of the accent as a sign: star, tick, slider.
const RING_PLACES: &[&[Key]] = &[
    &[],
    &[Key::Panel],
    &[Key::Card],
    &[Key::Raised],
    &[Key::Panel, Key::Hover],
    &[Key::Panel, Key::Selected],
];

const RINGS: &[Key] = &[Key::SpeakingRing, Key::PriorityRing, Key::Accent];

const MARKS_IN_PLACE: &[(&[Key], &[Key])] = &[
    (&[Key::AccentEdge], &[Key::Panel, Key::AccentSoft]),
    (&[Key::AccentEdge], &[Key::Panel, Key::Hover]),
    (&[Key::KnobOff], &[Key::Panel, Key::Selected]),
    (&[Key::KnobOff], &[Key::Raised, Key::Selected]),
    (&[Key::KnobOff], &[Key::Card, Key::Selected]),
    (&[Key::OnAccent], &[Key::Panel, Key::Accent]),
    (&[Key::OnAccent], &[Key::Raised, Key::Accent]),
];

/// Every pair of a theme.
pub(super) fn pairs(theme: &Theme) -> Vec<Pair> {
    let mut pairs = Vec::new();
    let mut add = |role, inks: &[Key], place: &[Key]| {
        pairs.extend(inks.iter().map(|ink| pair(theme, role, *ink, place)));
    };
    for (places, carried) in [(SURFACES, ON_SURFACES), (MESSAGES, ON_MESSAGES)] {
        for place in places {
            for (inks, on) in carried {
                add(Role::Text, inks, &[*place, *on].concat());
            }
        }
    }
    // Only in the thread, not in the excerpt of a menu.
    for place in MESSAGES.iter().filter(|place| place[0] == Key::Panel) {
        for on in SELECTED {
            add(Role::Text, &[Key::Text], &[*place, *on].concat());
        }
    }
    for (inks, place) in TEXTS_IN_PLACE {
        add(Role::Text, inks, place);
    }
    BADGE_PLACES
        .iter()
        .for_each(|on| add(Role::Mark, BADGES, on));
    RING_PLACES.iter().for_each(|on| add(Role::Mark, RINGS, on));
    for (inks, place) in MARKS_IN_PLACE {
        add(Role::Mark, inks, place);
    }
    pairs.extend(shadows::pairs(theme));
    pairs.extend(on_video(theme));
    pairs.extend(tints(theme));
    pairs
}

fn path(key: Key) -> String {
    format!("colors.{}", key.name())
}

pub(super) fn pair(theme: &Theme, role: Role, ink: Key, place: &[Key]) -> Pair {
    Pair {
        role,
        ink_key: path(ink),
        ink: theme.colors.get(ink),
        on: path(place.last().copied().unwrap_or(Key::Background)),
        layers: place.iter().map(|key| theme.colors.get(*key)).collect(),
    }
}

/// Texts and rings around a video.
fn on_video(theme: &Theme) -> Vec<Pair> {
    let on_black = |(role, ink): (Role, Key)| Pair {
        on: "video".to_owned(),
        layers: vec![VIDEO],
        ..pair(theme, role, ink, &[])
    };
    let inks = [
        (Role::Text, Key::OnVideo),
        (Role::Mark, Key::SpeakingRing),
        (Role::Mark, Key::PriorityRing),
        // Frame of the video that has the keyboard.
        (Role::Mark, Key::Accent),
    ];
    inks.map(on_black).to_vec()
}

/// Initials on their background, folders on the panels.
fn tints(theme: &Theme) -> Vec<Pair> {
    let initials = theme.avatars.named().map(|(tint, avatar)| Pair {
        role: Role::Text,
        ink_key: format!("avatars.{tint}.ink"),
        ink: Color::opaque(avatar.ink),
        on: format!("avatars.{tint}.fill"),
        layers: vec![Color::opaque(avatar.fill)],
    });
    let folders = theme.folders.named();
    let folders = folders.iter().flat_map(|(tint, color)| {
        [Key::Panel, Key::Card, Key::Raised].map(|place| Pair {
            ink_key: format!("folders.{tint}"),
            ink: Color::opaque(*color),
            ..pair(theme, Role::Mark, Key::Text, &[place])
        })
    });
    initials.into_iter().chain(folders).collect()
}
