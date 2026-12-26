//! Categories of the interface sounds (F357): each sound belongs to one,
//! and only one, through an exhaustive `match`.

use serde::{Deserialize, Serialize};

use super::CueKind;

/// Category of the sounds in the settings, with a switch that mutes
/// all of its sounds at once (F357, F358).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CueCategory {
    /// Arrivals and departures in voice.
    VoiceMoves,
    /// Microphone and headset.
    MicAndHeadset,
    /// Messages and mentions.
    Messages,
    /// Admin actions.
    AdminActions,
    /// Screen share, webcam and video launched for all (F483, F554).
    ScreenShare,
}

impl CueCategory {
    /// The categories, in display order (F357).
    pub(crate) const ALL: [CueCategory; 5] = [
        Self::VoiceMoves,
        Self::MicAndHeadset,
        Self::Messages,
        Self::AdminActions,
        Self::ScreenShare,
    ];

    /// Sounds of the category, in display order (F357): that of
    /// [`CueKind::ALL`].
    pub(crate) fn cues(self) -> impl Iterator<Item = CueKind> {
        CueKind::ALL
            .into_iter()
            .filter(move |kind| kind.category() == self)
    }
}

impl CueKind {
    /// Category of the sound (F357; S4 of `docs/v1.8/decisions.md`).
    pub(crate) fn category(self) -> CueCategory {
        match self {
            Self::Joined | Self::Left | Self::MovedIn | Self::MovedOut => CueCategory::VoiceMoves,
            Self::MicMuted
            | Self::MicUnmuted
            | Self::Deafened
            | Self::Undeafened
            | Self::Unheard => CueCategory::MicAndHeadset,
            Self::Mention | Self::DirectMessage | Self::Message => CueCategory::Messages,
            Self::AdminMuted
            | Self::AdminUnmuted
            | Self::Removed
            | Self::Kicked
            | Self::Banned
            | Self::Promoted
            | Self::Demoted
            | Self::ProfileModerated => CueCategory::AdminActions,
            Self::ShareStarted
            | Self::ShareStoppedByAdmin
            | Self::WebcamStarted
            | Self::VideoLaunched => CueCategory::ScreenShare,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F357: each sound belongs to one category and only one (exhaustive
    /// `match`); the categories list the 24 sounds in the order of the
    /// spec, with the S4 choices (moves in "Arrivals and departures", stop
    /// by an admin in "Share, webcam and video", moderated profile in "Admin actions").
    #[test]
    fn every_cue_belongs_to_exactly_one_category() {
        let listed: Vec<Vec<CueKind>> = CueCategory::ALL
            .iter()
            .map(|category| category.cues().collect())
            .collect();
        use CueKind::*;
        assert_eq!(
            listed,
            [
                vec![Joined, Left, MovedIn, MovedOut],
                vec![MicMuted, MicUnmuted, Deafened, Undeafened, Unheard],
                vec![Mention, DirectMessage, Message],
                vec![
                    AdminMuted,
                    AdminUnmuted,
                    Removed,
                    Kicked,
                    Banned,
                    Promoted,
                    Demoted,
                    ProfileModerated
                ],
                vec![
                    ShareStarted,
                    ShareStoppedByAdmin,
                    WebcamStarted,
                    VideoLaunched
                ],
            ]
        );
        assert_eq!(listed.concat().len(), CueKind::ALL.len());
    }
}
