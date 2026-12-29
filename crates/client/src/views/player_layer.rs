//! Holder of the YouTube player (F530, F533): the only place of the client
//! that owns the web component, whichever window carries it (F535). It draws
//! nothing. It carries out what the model asks, tells it what the page says,
//! has the windows of the player opened and closed ([`PlayerWindows`]), and
//! keeps the player at the place its window last recorded ([`PlayerPlace`]), in
//! the same draw turn. The system calls are made once the draw is over.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use disvoice_client_core::app::{
    AppView, Intent, PlaybackIntent, PlayerRoom, PlayerWindowView, ViewerMove, ViewerPlace,
};
use disvoice_client_core::player::{PlayerCommand, PlayerSeat, PlayerWindow};
use disvoice_platform::player::SystemPlayerHost;
use gpui::{App, Context, IntoElement, Render, Styled as _, Task, Window, canvas};
use tokio::sync::mpsc::UnboundedReceiver;
use tokio::sync::watch;

use super::player::{Laid, PlayerPlace};
use super::player_windows::PlayerWindows;

/// Sibling of the root, drawn after it.
pub(crate) struct PlayerLayer {
    seat: PlayerSeat<SystemPlayerHost>,
    /// Its place in the call view.
    place: PlayerPlace,
    windows: PlayerWindows,
    /// Where the player and the model were last told it is, in each window.
    followed: HashMap<PlayerWindow, Laid>,
    _commands: Task<()>,
    _views: Task<()>,
}

impl PlayerLayer {
    /// Carries out the commands of the engine, given once, and follows its
    /// screens for the windows of the player.
    pub(crate) fn new(
        (commands, views): (
            Option<UnboundedReceiver<PlayerCommand>>,
            watch::Receiver<Arc<AppView>>,
        ),
        place: PlayerPlace,
        windows: PlayerWindows,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = windows.intents().clone();
        let events = Rc::new(move |id, event| {
            events.send(Intent::Playback(PlaybackIntent::Player(id, event)));
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let Some(mut commands) = commands else {
                tracing::error!("video player: its commands already have a reader");
                return;
            };
            while let Some(command) = commands.recv().await {
                let done = this.update_in(cx, |this, window, cx| {
                    this.carry_out(command, window, cx);
                });
                if done.is_err() {
                    break;
                }
            }
        });
        Self {
            seat: PlayerSeat::new(SystemPlayerHost, events),
            place,
            windows,
            followed: HashMap::new(),
            _commands: task,
            _views: follow_views(views, window, cx),
        }
    }

    fn carry_out(&mut self, command: PlayerCommand, main: &Window, cx: &mut App) {
        let at = match &command {
            PlayerCommand::Open(_, at, _) => *at,
            PlayerCommand::Front(at) => return self.windows.front(*at, cx),
            // These name a player, wherever it is.
            PlayerCommand::Order(..) | PlayerCommand::Show(..) | PlayerCommand::Close(_) => {
                PlayerWindow::Main
            }
        };
        let seat = &mut self.seat;
        self.windows.with(at, main, cx, |window| {
            seat.apply(command, window.map(|window| window as _));
        });
    }

    /// The draw of a window is over: the player goes where its place is now,
    /// and the model learns whether it has one. The place first: a player is
    /// only opened or shown once the model knows of it.
    pub(super) fn follow(&mut self, at: PlayerWindow, laid: Laid) {
        let before = self.followed.insert(at, laid).unwrap_or_default();
        if laid == before {
            return;
        }
        if let Some(frame) = laid.frame() {
            self.seat.place(at, frame);
        }
        self.windows.laid(at, laid.frame());
        if laid.room() != before.room() {
            self.tell(PlaybackIntent::Room(at, laid.room()));
        }
    }

    /// Opens, updates and closes the windows as the model says. A player is
    /// always out of a window before it closes.
    fn follow_windows(&mut self, view: Option<&PlayerWindowView>, main: &Window, cx: &mut App) {
        let place = view.map_or(ViewerPlace::Call, |view| view.place);
        let windows = [
            (PlayerWindow::Fullscreen, place.fullscreen()),
            (PlayerWindow::Separate, place.window_open()),
        ];
        for (at, _) in windows.into_iter().filter(|(_, open)| !open) {
            self.close(at, cx);
        }
        for (at, _) in windows.into_iter().rev().filter(|(_, open)| *open) {
            let Some(view) = view else { continue };
            let known = self.windows.is_open(at);
            if !self.windows.follow(at, view, main, cx) {
                self.close(at, cx);
                self.tell(PlaybackIntent::Move(refused(at)));
            } else if !known {
                let seat = &mut self.seat;
                self.windows.with(at, main, cx, |window| {
                    if let Some(window) = window {
                        seat.arrived(at, window);
                    }
                });
            }
        }
    }

    fn close(&mut self, at: PlayerWindow, cx: &mut App) {
        self.seat.vacate(at);
        let laid = self.followed.remove(&at).unwrap_or_default();
        if laid.room() != PlayerRoom::Unknown {
            self.tell(PlaybackIntent::Room(at, PlayerRoom::Unknown));
        }
        self.windows.close(at, cx);
    }

    fn tell(&self, action: PlaybackIntent) {
        self.windows.intents().send(Intent::Playback(action));
    }
}

/// Where the video goes when the system refuses it this window.
pub(super) fn refused(at: PlayerWindow) -> ViewerMove {
    match at {
        PlayerWindow::Fullscreen => ViewerMove::ExitFullscreen,
        PlayerWindow::Separate | PlayerWindow::Main => ViewerMove::BringBack,
    }
}

/// Has the windows of the player follow the screens of the engine.
fn follow_views(
    mut views: watch::Receiver<Arc<AppView>>,
    window: &Window,
    cx: &mut Context<PlayerLayer>,
) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        loop {
            let view = views.borrow_and_update().player_window.clone();
            let updated = this.update_in(cx, |this, window, cx| {
                this.follow_windows(view.as_deref(), window, cx);
            });
            if updated.is_err() || views.changed().await.is_err() {
                break;
            }
        }
    })
}

impl Render for PlayerLayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (layer, place) = (cx.weak_entity(), self.place.clone());
        canvas(
            move |_, window, cx| {
                window.defer(cx, move |_, cx| {
                    let _ =
                        layer.update(cx, |layer, _| layer.follow(PlayerWindow::Main, place.get()));
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}
