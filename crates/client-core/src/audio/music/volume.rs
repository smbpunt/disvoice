//! What is heard of the music (F526): the volume the person chose, what a
//! priority speaker leaves of it, and the headset.

use serde::{Deserialize, Serialize};

use crate::audio::MuteState;

/// My own volume of what the channel plays, in percent, from 0 to 100%; 50% by
/// default, kept from one launch to the next. That of the music, and that of
/// the player of the videos.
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

/// Level of the music at 100% (F526), of what it was made at: -26 dB, so that
/// it stays behind the voices, and far below the limiter.
pub(crate) const MUSIC_FULL_LEVEL: f32 = 0.05;

/// Everything the level depends on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Heard {
    /// The volume I chose.
    pub(super) mine: ListenVolume,
    /// What a priority speaker leaves of the others (F434, F437), from 0 to
    /// 1; a member who speaks lowers nothing.
    pub(super) priority: f32,
    /// My headset.
    pub(super) headset: MuteState,
}

/// Level of the music, from 0 (silent) to [`MUSIC_FULL_LEVEL`]. Headset muted:
/// nothing is heard, and the playback goes on.
pub(super) fn heard_level(heard: Heard) -> f32 {
    match heard.headset {
        MuteState::Deafened => 0.0,
        MuteState::Open | MuteState::MicMuted => {
            let share = f32::from(heard.mine.percent()) / 100.0 * heard.priority;
            MUSIC_FULL_LEVEL * share.clamp(0.0, 1.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::test_signals::near;

    fn level(mine: u16, priority: f32, headset: MuteState) -> f32 {
        heard_level(Heard {
            mine: ListenVolume::from_percent(mine).unwrap(),
            priority,
            headset,
        })
    }

    /// F526: 100% is the 5% of before, -26 dB, and the scale is straight.
    #[test]
    fn the_scale_goes_from_silence_to_the_background() {
        for (mine, expected) in [(0, 0.0), (1, 0.0005), (50, 0.025), (100, 0.05)] {
            let found = level(mine, 1.0, MuteState::Open);
            assert!(near(found, expected, 0.05, 1e-5), "{mine}%: {found}");
        }
    }

    /// F526: mine, priority speaker, headset.
    #[test]
    fn the_volumes_multiply_and_a_muted_headset_hears_nothing() {
        const OPEN: MuteState = MuteState::Open;
        for (expected, mine, priority, headset) in [
            (1.0, 100, 1.0, OPEN),
            (0.5, 50, 1.0, OPEN),
            (0.1, 50, 0.2, OPEN),
            (0.0, 50, 0.0, OPEN),
            (0.0, 0, 1.0, OPEN),
            (0.5, 50, 1.0, MuteState::MicMuted),
            (0.0, 100, 1.0, MuteState::Deafened),
        ] {
            let found = level(mine, priority, headset) / MUSIC_FULL_LEVEL;
            assert!(
                near(found, expected, 1.0, 1e-5),
                "{mine} {priority} {headset:?}: {found}"
            );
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
