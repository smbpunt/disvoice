//! What is heard of a playback (F526): one function for the music and for the
//! player of the videos.

use disvoice_protocol::PlaybackVolume;
use serde::{Deserialize, Serialize};

use crate::audio::MuteState;

/// My own volume of the playbacks, in percent, from 0 to 100%; 50% by default,
/// kept from one launch to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub(crate) struct ListenVolume(u16);

/// Playback volume above 100%.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("playback volume above 100%")]
pub(crate) struct ListenVolumeOutOfRange;

impl ListenVolume {
    /// Greatest volume, in percent.
    pub(crate) const MAX_PERCENT: u16 = 100;

    /// Builds a volume; refuses more than 100%.
    pub(crate) fn from_percent(percent: u16) -> Result<Self, ListenVolumeOutOfRange> {
        if percent <= Self::MAX_PERCENT {
            Ok(Self(percent))
        } else {
            Err(ListenVolumeOutOfRange)
        }
    }

    /// In percent.
    pub(crate) fn percent(self) -> u16 {
        self.0
    }
}

impl Default for ListenVolume {
    fn default() -> Self {
        Self(50)
    }
}

impl TryFrom<u16> for ListenVolume {
    type Error = ListenVolumeOutOfRange;

    fn try_from(percent: u16) -> Result<Self, Self::Error> {
        Self::from_percent(percent)
    }
}

impl From<ListenVolume> for u16 {
    fn from(volume: ListenVolume) -> Self {
        volume.0
    }
}

/// Everything the level depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Heard {
    /// Common to the channel, set by who controls.
    pub(crate) common: PlaybackVolume,
    /// Mine.
    pub(crate) mine: ListenVolume,
    /// What a priority speaker leaves of the others (F434, F437), from 0 to
    /// 1; a member who speaks lowers nothing.
    pub(crate) priority: f32,
    /// My headset.
    pub(crate) headset: MuteState,
}

/// Level of the playback, from 0 (silent) to 1 (as it was made). Headset
/// muted: nothing is heard, and the playback goes on.
pub(crate) fn heard_level(heard: Heard) -> f32 {
    match heard.headset {
        MuteState::Deafened => 0.0,
        MuteState::Open | MuteState::MicMuted => {
            // At most 100 × 100: exact in an f32.
            let volumes = heard.common.get() as f32 * f32::from(heard.mine.percent());
            (volumes / 10_000.0 * heard.priority).clamp(0.0, 1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::PlayerVolume;

    fn percent(common: u64, mine: u16, priority: f32, headset: MuteState) -> u8 {
        PlayerVolume::from_level(heard_level(Heard {
            common: PlaybackVolume::new(common).unwrap(),
            mine: ListenVolume::from_percent(mine).unwrap(),
            priority,
            headset,
        }))
        .percent()
    }

    /// F526: common, mine, priority speaker, headset.
    #[test]
    fn the_volumes_multiply_and_a_muted_headset_hears_nothing() {
        const OPEN: MuteState = MuteState::Open;
        for (expected, common, mine, priority, headset) in [
            (100, 100, 100, 1.0, OPEN),
            (50, 100, 50, 1.0, OPEN),
            (20, 40, 50, 1.0, OPEN),
            (4, 40, 50, 0.2, OPEN),
            (0, 40, 50, 0.0, OPEN),
            (0, 0, 100, 1.0, OPEN),
            (0, 100, 0, 1.0, OPEN),
            (50, 100, 50, 1.0, MuteState::MicMuted),
            (0, 100, 100, 1.0, MuteState::Deafened),
        ] {
            let found = percent(common, mine, priority, headset);
            assert_eq!(found, expected, "{common} {mine} {priority} {headset:?}");
        }
    }

    #[test]
    fn my_volume_starts_at_half_and_is_bounded() {
        assert_eq!(ListenVolume::default().percent(), 50);
        assert!(ListenVolume::from_percent(101).is_err());
        assert!(serde_json::from_str::<ListenVolume>("101").is_err());
        let kept = serde_json::to_string(&ListenVolume::from_percent(30).unwrap()).unwrap();
        assert_eq!(kept, "30");
    }
}
