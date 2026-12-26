//! Does the YouTube player play (F532, F533)? Its web component is laid over
//! the window: it cannot be under anything, and never plays unseen. Paused
//! here, the video goes on for the others.

use super::{MainView, Scene};
use crate::app::overlay::Overlay;
use crate::desktop::{WindowLook, WindowSeen};

/// Is there room for the player, as the interface last laid the window that
/// carries it ([`stage_layout`])?
///
/// [`stage_layout`]: crate::app::stage_layout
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

/// The window that carries the player, and what can hide it there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlayerCarrier {
    /// The call view of the main window.
    Call {
        /// Open over it, where the player would hide it.
        over: Option<Overlay>,
    },
    /// Its separate window, or its fullscreen (F535): what is seen of it. What
    /// the main window displays does not matter.
    Apart(WindowLook),
}

/// What the player adds to the scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PlayerScene {
    pub(crate) carrier: PlayerCarrier,
    /// In that window.
    pub(crate) room: PlayerRoom,
}

/// Why the player is off the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerHidden {
    /// Its window is minimized or hidden.
    WindowReduced,
    /// A fullscreen of Disvoice is in front.
    BehindFullscreen,
    /// Another window of Disvoice is in front of a part of its own.
    UnderWindow,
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
    let window = match player.carrier {
        PlayerCarrier::Call { .. } => scene.main_window,
        PlayerCarrier::Apart(look) => look.seen,
    };
    match window {
        WindowSeen::Reduced => return Some(PlayerHidden::WindowReduced),
        WindowSeen::Covered => return Some(PlayerHidden::BehindFullscreen),
        WindowSeen::Visible => {}
    }
    let over = match player.carrier {
        PlayerCarrier::Call { .. } if scene.main_view == MainView::Elsewhere => {
            Some(PlayerHidden::CallNotShown)
        }
        PlayerCarrier::Call { over } => over.map(|_| PlayerHidden::Overlay),
        PlayerCarrier::Apart(look) => look.overlapped.then_some(PlayerHidden::UnderWindow),
    };
    over.or(match player.room {
        PlayerRoom::Unknown => Some(PlayerHidden::NotLaid),
        PlayerRoom::TooSmall => Some(PlayerHidden::NoRoom),
        PlayerRoom::Enough => None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: PlayerScene = PlayerScene {
        carrier: PlayerCarrier::Call { over: None },
        room: PlayerRoom::Enough,
    };
    const ROOMS: [PlayerRoom; 3] = [
        PlayerRoom::Unknown,
        PlayerRoom::Enough,
        PlayerRoom::TooSmall,
    ];
    const SEEN: [WindowSeen; 3] = [
        WindowSeen::Visible,
        WindowSeen::Reduced,
        WindowSeen::Covered,
    ];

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
            carrier: PlayerCarrier::Call {
                over: Some(Overlay::ShareMenu),
            },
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
        for window in SEEN {
            for view in [MainView::Call, MainView::Elsewhere] {
                for over in std::iter::once(None).chain(Overlay::ALL.map(Some)) {
                    for room in ROOMS {
                        let carrier = PlayerCarrier::Call { over };
                        let player = PlayerScene { carrier, room };
                        playing += usize::from(hidden(window, view, player).is_none());
                    }
                }
            }
        }
        assert_eq!(playing, 1);
    }

    fn apart(seen: WindowSeen, overlapped: bool, room: PlayerRoom) -> PlayerScene {
        let look = WindowLook {
            seen,
            fullscreen: false,
            overlapped,
        };
        PlayerScene {
            carrier: PlayerCarrier::Apart(look),
            room,
        }
    }

    /// F533, line by line, for a window of its own and for fullscreen: only
    /// that window counts.
    #[test]
    fn apart_only_its_own_window_counts() {
        use PlayerRoom::{Enough, TooSmall, Unknown};
        use WindowSeen::{Covered, Reduced, Visible};
        for (player, expected) in [
            (apart(Visible, false, Enough), None),
            (
                apart(Reduced, false, Enough),
                Some(PlayerHidden::WindowReduced),
            ),
            (
                apart(Covered, false, Enough),
                Some(PlayerHidden::BehindFullscreen),
            ),
            (
                apart(Visible, true, Enough),
                Some(PlayerHidden::UnderWindow),
            ),
            (apart(Visible, false, Unknown), Some(PlayerHidden::NotLaid)),
            (apart(Visible, false, TooSmall), Some(PlayerHidden::NoRoom)),
        ] {
            for main in SEEN {
                for view in [MainView::Call, MainView::Elsewhere] {
                    let found = hidden(main, view, player);
                    assert_eq!(found, expected, "{main:?} {view:?} {player:?}");
                }
            }
        }
    }

    /// Apart too, a single state of its window lets it play.
    #[test]
    fn apart_it_plays_only_with_everything_right() {
        let mut playing = 0;
        for seen in SEEN {
            for overlapped in [false, true] {
                for room in ROOMS {
                    let player = apart(seen, overlapped, room);
                    let found = hidden(WindowSeen::Visible, MainView::Call, player);
                    playing += usize::from(found.is_none());
                }
            }
        }
        assert_eq!(playing, 1);
    }
}
