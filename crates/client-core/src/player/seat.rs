//! Seat of the player in the interface: applies the commands of the model to
//! the web component. One player at most, and none by itself.

use std::rc::Rc;

use super::{
    PlayerControls as _, PlayerEvent, PlayerFault, PlayerFrame, PlayerHost, PlayerOrder,
    PlayerSetup, PlayerShown, PlayerSurface as _,
};

/// Number of a player: what the page of a closed one still says is
/// recognized, and ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PlayerId(pub(crate) u64);

/// What the model asks of the interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerCommand {
    /// Opens a player: only after the agreement and a click (F530, F531).
    Open(PlayerId, PlayerSetup),
    /// Passes this order on.
    Order(PlayerId, PlayerOrder),
    /// Shows it, or takes it off the screen.
    Show(PlayerId, PlayerShown),
    /// Frees it.
    Close(PlayerId),
}

/// Where the seat sends what its players say, each with its number.
pub type SeatEvents = Rc<dyn Fn(PlayerId, PlayerEvent)>;

/// The player of the interface, and where it is laid.
pub struct PlayerSeat<H: PlayerHost> {
    host: H,
    events: SeatEvents,
    seated: Option<(PlayerId, H::Player)>,
    frame: Option<PlayerFrame>,
}

impl<H: PlayerHost> PlayerSeat<H> {
    /// An empty seat.
    pub fn new(host: H, events: SeatEvents) -> Self {
        Self {
            host,
            events,
            seated: None,
            frame: None,
        }
    }

    /// Applies a command of the model; `window` is the one that shows the
    /// video now. A command for a player already replaced does nothing.
    pub fn apply(&mut self, command: PlayerCommand, window: &H::Window) {
        match command {
            PlayerCommand::Open(id, setup) => self.open(id, &setup, window),
            PlayerCommand::Order(id, order) => {
                if let Some(player) = self.player(id) {
                    player.order(order);
                }
            }
            PlayerCommand::Show(id, shown) => {
                if let Some(player) = self.player(id) {
                    player.show(shown);
                }
            }
            PlayerCommand::Close(id) => {
                self.seated.take_if(|(seated, _)| *seated == id);
            }
        }
    }

    /// The interface lays the player here; kept for the next one.
    pub fn place(&mut self, frame: PlayerFrame) {
        if self.frame == Some(frame) {
            return;
        }
        self.frame = Some(frame);
        if let Some((_, player)) = &mut self.seated {
            player.place(frame);
        }
    }

    fn open(&mut self, id: PlayerId, setup: &PlayerSetup, window: &H::Window) {
        // The one before is freed first: never two at a time.
        self.seated = None;
        let events = Rc::clone(&self.events);
        let events = Box::new(move |event| events(id, event));
        match self.host.open(window, setup, events) {
            Ok(mut player) => {
                if let Some(frame) = self.frame {
                    player.place(frame);
                }
                self.seated = Some((id, player));
            }
            Err(error) => {
                tracing::warn!("video player: {error}");
                (self.events)(id, PlayerEvent::Failed(PlayerFault::NotStarted));
            }
        }
    }

    fn player(&mut self, id: PlayerId) -> Option<&mut H::Player> {
        let seated = self.seated.as_mut();
        seated.filter(|(seated, _)| *seated == id).map(|(_, p)| p)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use disvoice_protocol::VideoId;

    use super::super::fake::{FakeCall, FakeHost};
    use super::super::{PlayerError, PlayerVolume};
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
            volume: PlayerVolume::from_level(0.5),
        }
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
        seat.place(FRAME);
        assert_eq!(host.open_now(), 0);
        let (first, second) = (PlayerId(1), PlayerId(2));
        seat.apply(PlayerCommand::Open(first, setup()), &());
        assert_eq!(host.take_calls(), [FakeCall::Placed(FRAME)]);
        seat.place(FRAME);
        seat.apply(PlayerCommand::Order(second, PlayerOrder::Play), &());
        assert_eq!(host.take_calls(), []);
        seat.apply(PlayerCommand::Show(first, PlayerShown::Shown), &());
        seat.apply(PlayerCommand::Order(first, PlayerOrder::Play), &());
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
        seat.apply(PlayerCommand::Open(PlayerId(1), setup()), &());
        seat.apply(PlayerCommand::Open(PlayerId(2), setup()), &());
        assert_eq!((host.opened(), host.open_now()), (2, 1));
        assert_eq!(host.most_at_once(), 1);
        // Late: that player is already gone.
        seat.apply(PlayerCommand::Close(PlayerId(1)), &());
        assert_eq!(host.open_now(), 1);
        seat.apply(PlayerCommand::Close(PlayerId(2)), &());
        assert_eq!(host.open_now(), 0);
    }

    /// F538: a component that does not start is told apart from a breakdown.
    #[test]
    fn a_component_that_does_not_start_is_told() {
        let host = FakeHost::refusing(PlayerError::Missing);
        assert_eq!(host.support(), Err(PlayerError::Missing));
        let (mut seat, heard) = seat(&host);
        seat.apply(PlayerCommand::Open(PlayerId(1), setup()), &());
        let not_started = PlayerEvent::Failed(PlayerFault::NotStarted);
        assert_eq!(*heard.borrow(), [(PlayerId(1), not_started)]);
    }
}
