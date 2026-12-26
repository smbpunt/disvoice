//! System without a player: nothing opens, "Watch" says why (F538).

use disvoice_client_core::player::{
    PlayerControls, PlayerError, PlayerEvents, PlayerFrame, PlayerHost, PlayerOrder, PlayerSetup,
    PlayerShown, PlayerSurface,
};
use raw_window_handle::HasWindowHandle;

/// The web component of this system: none.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemPlayerHost;

/// A player of this system: there is never one.
pub enum SystemPlayer {}

impl PlayerHost for SystemPlayerHost {
    type Window = dyn HasWindowHandle;
    type Player = SystemPlayer;

    fn support(&self) -> Result<(), PlayerError> {
        Err(PlayerError::Missing)
    }

    fn open(
        &self,
        _: &Self::Window,
        _: &PlayerSetup,
        _: PlayerEvents,
    ) -> Result<SystemPlayer, PlayerError> {
        Err(PlayerError::Missing)
    }
}

impl PlayerControls for SystemPlayer {
    fn order(&mut self, _: PlayerOrder) {
        match *self {}
    }
}

impl PlayerSurface for SystemPlayer {
    fn place(&mut self, _: PlayerFrame) {
        match *self {}
    }

    fn show(&mut self, _: PlayerShown) {
        match *self {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_without_a_player_says_it_is_missing() {
        assert_eq!(SystemPlayerHost.support(), Err(PlayerError::Missing));
    }
}
