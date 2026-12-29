//! Seat of the player in the interface: applies the commands of the model to
//! the web component. One player at most, and none by itself.

use std::collections::HashMap;
use std::rc::Rc;

use super::{
    PlayerControls as _, PlayerEvent, PlayerFault, PlayerFrame, PlayerHost, PlayerOrder,
    PlayerSetup, PlayerShown, PlayerSurface as _,
};

/// Number of a player: what the page of a closed one still says is
/// recognized, and ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerId(pub(crate) u64);

/// The window that carries the player (F535). A player never passes from one
/// to another: it is freed, and another opens where the others are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayerWindow {
    /// The main one, in the call view.
    Main,
    /// One of its own.
    Separate,
    /// The one that fills a screen.
    Fullscreen,
}

/// What the model asks of the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerCommand {
    /// Opens a player in this window: only after the agreement and a click
    /// (F530, F531).
    Open(PlayerId, PlayerWindow, PlayerSetup),
    /// Passes this order on.
    Order(PlayerId, PlayerOrder),
    /// Shows it, or takes it off the screen.
    Show(PlayerId, PlayerShown),
    /// Frees it.
    Close(PlayerId),
    /// Brings this window before the others: the player stays as it is.
    Front(PlayerWindow),
}

/// Where the seat sends what its players say, each with its number.
pub type SeatEvents = Rc<dyn Fn(PlayerId, PlayerEvent)>;

/// What the model asked for: which player, where and how.
struct Asked {
    id: PlayerId,
    at: PlayerWindow,
    setup: PlayerSetup,
    shown: PlayerShown,
}

/// The player there is.
struct Seated<P> {
    asked: Asked,
    player: P,
}

/// The player of the interface, and where each window lays it.
pub struct PlayerSeat<H: PlayerHost> {
    host: H,
    events: SeatEvents,
    seated: Option<Seated<H::Player>>,
    /// A player whose window is not there.
    awaited: Option<Asked>,
    frames: HashMap<PlayerWindow, PlayerFrame>,
}

impl<H: PlayerHost> PlayerSeat<H> {
    /// An empty seat.
    pub fn new(host: H, events: SeatEvents) -> Self {
        Self {
            host,
            events,
            seated: None,
            awaited: None,
            frames: HashMap::new(),
        }
    }

    /// Applies a command of the model; `window` is the one a
    /// [`PlayerCommand::Open`] names. `None`, not there yet: the player waits
    /// for it ([`Self::arrived`]). A command for a player already replaced
    /// does nothing.
    pub fn apply(&mut self, command: PlayerCommand, window: Option<&H::Window>) {
        match command {
            PlayerCommand::Open(id, at, setup) => {
                // The one before is freed first: never two at a time.
                self.seated = None;
                self.awaited = None;
                let asked = Asked {
                    id,
                    at,
                    setup,
                    shown: PlayerShown::Hidden,
                };
                match window {
                    Some(window) => self.open(asked, window),
                    None => self.awaited = Some(asked),
                }
            }
            PlayerCommand::Order(id, order) => {
                if let Some(player) = self.player(id) {
                    player.order(order);
                }
            }
            PlayerCommand::Show(id, shown) => {
                if let Some(awaited) = self.awaited.as_mut().filter(|awaited| awaited.id == id) {
                    awaited.shown = shown;
                }
                let seated = self.seated.as_mut();
                if let Some(seated) = seated.filter(|seated| seated.asked.id == id) {
                    seated.asked.shown = shown;
                    seated.player.show(shown);
                }
            }
            PlayerCommand::Close(id) => {
                self.awaited.take_if(|awaited| awaited.id == id);
                self.seated.take_if(|seated| seated.asked.id == id);
            }
            // For whoever holds the windows.
            PlayerCommand::Front(_) => {}
        }
    }

    /// This window lays the player here; kept for the next one.
    pub fn place(&mut self, at: PlayerWindow, frame: PlayerFrame) {
        if self.frames.insert(at, frame) == Some(frame) {
            return;
        }
        if let Some(seated) = self.seated.as_mut().filter(|seated| seated.asked.at == at) {
            seated.player.place(frame);
        }
    }

    /// This window has just opened: a player may be waiting for it.
    pub fn arrived(&mut self, at: PlayerWindow, window: &H::Window) {
        let Some(awaited) = self.awaited.take_if(|awaited| awaited.at == at) else {
            return;
        };
        let (id, shown) = (awaited.id, awaited.shown);
        self.open(awaited, window);
        if let Some(player) = self.player(id) {
            player.show(shown);
        }
    }

    /// This window is about to close: what it carries is freed before, and its
    /// place forgotten. The model closes that player on its own; until it does,
    /// it waits for the window: both may cross on the way, and the window open
    /// again at once.
    pub fn vacate(&mut self, at: PlayerWindow) {
        if let Some(seated) = self.seated.take_if(|seated| seated.asked.at == at) {
            self.awaited = Some(seated.asked);
        }
        self.frames.remove(&at);
    }

    fn open(&mut self, asked: Asked, window: &H::Window) {
        let id = asked.id;
        let events = Rc::clone(&self.events);
        let events = Box::new(move |event| events(id, event));
        match self.host.open(window, &asked.setup, events) {
            Ok(mut player) => {
                if let Some(frame) = self.frames.get(&asked.at) {
                    player.place(*frame);
                }
                self.seated = Some(Seated { asked, player });
            }
            Err(error) => {
                tracing::warn!("video player: {error}");
                (self.events)(id, PlayerEvent::Failed(PlayerFault::NotStarted));
            }
        }
    }

    fn player(&mut self, id: PlayerId) -> Option<&mut H::Player> {
        let seated = self.seated.as_mut();
        seated
            .filter(|seated| seated.asked.id == id)
            .map(|seated| &mut seated.player)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use disvoice_protocol::VideoId;

    use super::super::fake::{FakeCall, FakeHost};
    use super::super::{PlayerError, PlayerMute, PlayerSound, PlayerVolume};
    use super::PlayerWindow::{Fullscreen, Main, Separate};
    use super::*;

    const FRAME: PlayerFrame = PlayerFrame {
        x: 10.0,
        y: 20.0,
        width: 640.0,
        height: 360.0,
    };

    fn setup() -> PlayerSetup {
        PlayerSetup {
            video: VideoId::new("dQw4w9WgXcQ").unwrap(),
            sound: PlayerSound {
                volume: PlayerVolume::from_level(0.5),
                mute: PlayerMute::Off,
            },
        }
    }

    fn open(id: u64, at: PlayerWindow) -> PlayerCommand {
        PlayerCommand::Open(PlayerId(id), at, setup())
    }

    type Heard = Rc<RefCell<Vec<(PlayerId, PlayerEvent)>>>;

    fn seat(host: &FakeHost) -> (PlayerSeat<FakeHost>, Heard) {
        let heard = Heard::default();
        let sink = Rc::clone(&heard);
        let events: SeatEvents = Rc::new(move |id, event| sink.borrow_mut().push((id, event)));
        (PlayerSeat::new(host.clone(), events), heard)
    }

    #[test]
    fn a_player_takes_its_place_and_only_its_own_commands() {
        let host = FakeHost::default();
        let (mut seat, heard) = seat(&host);
        seat.place(Main, FRAME);
        assert_eq!(host.open_now(), 0);
        let (first, second) = (PlayerId(1), PlayerId(2));
        seat.apply(open(1, Main), Some(&()));
        assert_eq!(host.take_calls(), [FakeCall::Placed(FRAME)]);
        seat.place(Main, FRAME);
        seat.apply(PlayerCommand::Order(second, PlayerOrder::Play), Some(&()));
        assert_eq!(host.take_calls(), []);
        seat.apply(PlayerCommand::Show(first, PlayerShown::Shown), Some(&()));
        seat.apply(PlayerCommand::Order(first, PlayerOrder::Play), Some(&()));
        assert_eq!(
            host.take_calls(),
            [
                FakeCall::Shown(PlayerShown::Shown),
                FakeCall::Ordered(PlayerOrder::Play)
            ]
        );
        host.say(PlayerEvent::NeedsClick);
        assert_eq!(*heard.borrow(), [(first, PlayerEvent::NeedsClick)]);
    }

    /// F530: the component is freed at the close, and never two at a time.
    #[test]
    fn a_player_is_freed_by_the_close_or_by_the_next_one() {
        let host = FakeHost::default();
        let (mut seat, _) = seat(&host);
        seat.apply(open(1, Main), Some(&()));
        seat.apply(open(2, Main), Some(&()));
        assert_eq!((host.opened(), host.open_now()), (2, 1));
        assert_eq!(host.most_at_once(), 1);
        // Late: that player is already gone.
        seat.apply(PlayerCommand::Close(PlayerId(1)), Some(&()));
        assert_eq!(host.open_now(), 1);
        seat.apply(PlayerCommand::Close(PlayerId(2)), Some(&()));
        assert_eq!(host.open_now(), 0);
    }

    /// F538: a component that does not start is told apart from a breakdown.
    #[test]
    fn a_component_that_does_not_start_is_told() {
        let host = FakeHost::refusing(PlayerError::Missing);
        assert_eq!(host.support(), Err(PlayerError::Missing));
        let (mut seat, heard) = seat(&host);
        seat.apply(open(1, Main), Some(&()));
        let not_started = PlayerEvent::Failed(PlayerFault::NotStarted);
        assert_eq!(*heard.borrow(), [(PlayerId(1), not_started)]);
    }

    /// F535: each window lays its own player; that of the others does not move
    /// it, and the next one takes the place of its own window.
    #[test]
    fn each_window_lays_its_own_player() {
        let host = FakeHost::default();
        let (mut seat, _) = seat(&host);
        let apart = PlayerFrame { x: 0.0, ..FRAME };
        seat.place(Main, FRAME);
        seat.apply(open(1, Main), Some(&()));
        host.take_calls();
        seat.place(Separate, apart);
        assert_eq!(host.take_calls(), []);
        seat.apply(open(2, Separate), Some(&()));
        assert_eq!(host.take_calls(), [FakeCall::Placed(apart)]);
        assert_eq!((host.open_now(), host.most_at_once()), (1, 1));
        // The window that closes takes its player, and its place, with it.
        seat.vacate(Main);
        assert_eq!(host.open_now(), 1);
        seat.vacate(Separate);
        assert_eq!(host.open_now(), 0);
        seat.apply(open(3, Separate), Some(&()));
        assert_eq!(host.take_calls(), []);
    }

    /// F535: asked for before its window opened, the player waits for it, and
    /// for no other; closed meanwhile, it never opens.
    #[test]
    fn a_player_waits_for_its_window() {
        let host = FakeHost::default();
        let (mut seat, _) = seat(&host);
        seat.apply(open(1, Main), Some(&()));
        seat.apply(open(2, Fullscreen), None);
        assert_eq!(host.open_now(), 0, "the one before is freed all the same");
        seat.apply(PlayerCommand::Show(PlayerId(2), PlayerShown::Shown), None);
        seat.arrived(Separate, &());
        assert_eq!(host.open_now(), 0);
        seat.arrived(Fullscreen, &());
        assert_eq!(host.take_calls(), [FakeCall::Shown(PlayerShown::Shown)]);
        seat.arrived(Fullscreen, &());
        assert_eq!((host.opened(), host.open_now()), (2, 1));

        seat.apply(open(3, Separate), None);
        seat.apply(PlayerCommand::Close(PlayerId(3)), None);
        seat.arrived(Separate, &());
        assert_eq!((host.opened(), host.open_now()), (2, 0));
        assert_eq!(host.most_at_once(), 1);
    }

    /// A window closed then open again before the model was heard: the player
    /// it still counts on is there. Closed by the model, it is not.
    #[test]
    fn a_player_comes_back_with_its_window() {
        let host = FakeHost::default();
        let (mut seat, _) = seat(&host);
        seat.apply(open(1, Separate), Some(&()));
        seat.apply(PlayerCommand::Show(PlayerId(1), PlayerShown::Shown), None);
        host.take_calls();
        seat.vacate(Separate);
        assert_eq!(host.open_now(), 0);
        seat.arrived(Separate, &());
        assert_eq!(host.take_calls(), [FakeCall::Shown(PlayerShown::Shown)]);
        seat.vacate(Separate);
        seat.apply(PlayerCommand::Close(PlayerId(1)), None);
        seat.arrived(Separate, &());
        assert_eq!((host.opened(), host.open_now()), (2, 0));
    }
}
