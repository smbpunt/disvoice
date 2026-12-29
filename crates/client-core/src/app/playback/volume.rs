//! The volume kept for the player of the videos (F526), as the player takes it
//! and gives it. The sound of the player itself is in
//! [`sound`](super::sound); that of the music, in [`crate::audio`].

use crate::audio::ListenVolume;
use crate::player::PlayerVolume;

impl From<ListenVolume> for PlayerVolume {
    fn from(volume: ListenVolume) -> Self {
        Self::from_level(f32::from(volume.percent()) / 100.0)
    }
}

impl From<PlayerVolume> for ListenVolume {
    fn from(volume: PlayerVolume) -> Self {
        // At most 100, like ours.
        Self::from_percent(volume.percent().into()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Kept, then given back: the same.
    #[test]
    fn the_volume_of_the_player_is_kept_as_it_is() {
        for percent in 0..=ListenVolume::MAX_PERCENT {
            let kept = ListenVolume::from_percent(percent).unwrap();
            assert_eq!(ListenVolume::from(PlayerVolume::from(kept)), kept);
        }
    }
}
