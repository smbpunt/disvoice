//! Holder of the YouTube player (F530, F533): the only place of the client
//! that owns the web component. It draws nothing. It carries out what the
//! model asks, tells it what the page says, and keeps the player at the place
//! the call view last recorded ([`PlayerPlace`]), in the same draw turn. The
//! system calls are made once the draw is over.

use std::rc::Rc;

use disvoice_client_core::app::{Intent, PlaybackIntent};
use disvoice_client_core::player::{PlayerCommand, PlayerSeat};
use disvoice_platform::player::SystemPlayerHost;
use gpui::{Context, IntoElement, Render, Styled as _, Task, Window, canvas};
use tokio::sync::mpsc::UnboundedReceiver;

use super::player::{Laid, PlayerPlace};
use crate::intents::Intents;

/// Sibling of the root, drawn after it.
pub(crate) struct PlayerLayer {
    seat: PlayerSeat<SystemPlayerHost>,
    place: PlayerPlace,
    /// Where the player and the model were last told it is.
    followed: Laid,
    intents: Intents,
    _commands: Task<()>,
}

impl PlayerLayer {
    /// Carries out the commands of the engine, given once.
    pub(crate) fn new(
        commands: Option<UnboundedReceiver<PlayerCommand>>,
        place: PlayerPlace,
        intents: Intents,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let events = intents.clone();
        let events = Rc::new(move |id, event| {
            events.send(Intent::Playback(PlaybackIntent::Player(id, event)));
        });
        let task = cx.spawn_in(window, async move |this, cx| {
            let Some(mut commands) = commands else {
                tracing::error!("video player: its commands already have a reader");
                return;
            };
            while let Some(command) = commands.recv().await {
                let done = this.update_in(cx, |this, window, _| {
                    this.seat.apply(command, &*window);
                });
                if done.is_err() {
                    break;
                }
            }
        });
        Self {
            seat: PlayerSeat::new(SystemPlayerHost, events),
            place,
            followed: Laid::Nowhere,
            intents,
            _commands: task,
        }
    }

    /// The draw is over: the player goes where its place is now, and the model
    /// learns whether it has one. The place first: a player is only opened or
    /// shown once the model knows of it.
    fn follow(&mut self) {
        let laid = self.place.get();
        if laid == self.followed {
            return;
        }
        if let Some(frame) = laid.frame() {
            self.seat.place(frame);
        }
        if laid.room() != self.followed.room() {
            let room = PlaybackIntent::Room(laid.room());
            self.intents.send(Intent::Playback(room));
        }
        self.followed = laid;
    }
}

impl Render for PlayerLayer {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let layer = cx.weak_entity();
        canvas(
            move |_, window, cx| {
                window.defer(cx, move |_, cx| {
                    let _ = layer.update(cx, |layer, _| layer.follow());
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0()
    }
}
