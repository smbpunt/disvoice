//! Does the YouTube player play (F532, F533)? Its web component is laid over
//! the window: it cannot be under anything, and never plays unseen. Paused
//! here, the video goes on for the others.

use super::{MainView, Scene};
use crate::app::overlay::Overlay;
use crate::desktop::WindowSeen;

/// Is there room for the player, as the interface last laid the call view
/// ([`player_layout`])?
///
/// [`player_layout`]: crate::app::player_layout
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlayerRoom {
    /// Not laid yet.
    #[default]
    Unknown,
    /// 200 × 200 points or more.
    Enough,
    /// Less: YouTube allows no smaller player.
    TooSmall,
}

/// What the player adds to the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlayerScene {
    /// Open over the main window, where the player would hide it.
    pub(crate) over: Option<Overlay>,
    pub(crate) room: PlayerRoom,
}

/// Why the player is off the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerHidden {
    /// The window is minimized or hidden.
    WindowReduced,
    /// A fullscreen of Disvoice is in front.
    BehindFullscreen,
    /// The call is not displayed: chat, settings, home, another server.
    CallNotShown,
    /// A panel, a card or a menu is open over the call.
    Overlay,
    /// Its place is not known yet.
    NotLaid,
    /// Not enough room: the window is to be made larger, or the video opened
    /// apart (F532).
    NoRoom,
}

/// The rule: `None`, it is in its place and plays; otherwise it is paused and
/// off the screen. Behind another application, it goes on: the system says
/// [`WindowSeen::Visible`].
pub(crate) fn player_hidden(scene: &Scene, player: PlayerScene) -> Option<PlayerHidden> {
    match scene.main_window {
        WindowSeen::Reduced => return Some(PlayerHidden::WindowReduced),
        WindowSeen::Covered => return Some(PlayerHidden::BehindFullscreen),
        WindowSeen::Visible => {}
    }
    match (scene.main_view, player.over, player.room) {
        (MainView::Elsewhere, _, _) => Some(PlayerHidden::CallNotShown),
        (MainView::Call, Some(_), _) => Some(PlayerHidden::Overlay),
        (MainView::Call, None, PlayerRoom::Unknown) => Some(PlayerHidden::NotLaid),
        (MainView::Call, None, PlayerRoom::TooSmall) => Some(PlayerHidden::NoRoom),
        (MainView::Call, None, PlayerRoom::Enough) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: PlayerScene = PlayerScene {
        over: None,
        room: PlayerRoom::Enough,
    };

    fn hidden(
        main_window: WindowSeen,
        main_view: MainView,
        player: PlayerScene,
    ) -> Option<PlayerHidden> {
        let scene = Scene {
            main_window,
            main_view,
            large: None,
            videos: Vec::new(),
        };
        player_hidden(&scene, player)
    }

    /// F533, line by line.
    #[test]
    fn the_player_never_plays_unseen() {
        use WindowSeen::{Covered, Reduced, Visible};
        let menu = PlayerScene {
            over: Some(Overlay::ShareMenu),
            ..FREE
        };
        let short = PlayerScene {
            room: PlayerRoom::TooSmall,
            ..FREE
        };
        let unknown = PlayerScene {
            room: PlayerRoom::Unknown,
            ..FREE
        };
        for (window, view, player, expected) in [
            // In its place; behind another application too.
            (Visible, MainView::Call, FREE, None),
            (
                Visible,
                MainView::Elsewhere,
                FREE,
                Some(PlayerHidden::CallNotShown),
            ),
            (
                Reduced,
                MainView::Call,
                FREE,
                Some(PlayerHidden::WindowReduced),
            ),
            (
                Covered,
                MainView::Call,
                FREE,
                Some(PlayerHidden::BehindFullscreen),
            ),
            (Visible, MainView::Call, menu, Some(PlayerHidden::Overlay)),
            (Visible, MainView::Call, short, Some(PlayerHidden::NoRoom)),
            (
                Visible,
                MainView::Call,
                unknown,
                Some(PlayerHidden::NotLaid),
            ),
        ] {
            let found = hidden(window, view, player);
            assert_eq!(found, expected, "{window:?} {view:?} {player:?}");
        }
    }

    /// It plays in a single case of all of them.
    #[test]
    fn it_plays_only_with_everything_right() {
        let mut playing = 0;
        for window in [
            WindowSeen::Visible,
            WindowSeen::Reduced,
            WindowSeen::Covered,
        ] {
            for view in [MainView::Call, MainView::Elsewhere] {
                for over in std::iter::once(None).chain(Overlay::ALL.map(Some)) {
                    for room in [
                        PlayerRoom::Unknown,
                        PlayerRoom::Enough,
                        PlayerRoom::TooSmall,
                    ] {
                        let player = PlayerScene { over, room };
                        playing += usize::from(hidden(window, view, player).is_none());
                    }
                }
            }
        }
        assert_eq!(playing, 1);
    }
}
