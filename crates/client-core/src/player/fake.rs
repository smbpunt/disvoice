//! Fake web component for the tests: opens nothing, contacts nobody, and
//! remembers what it was asked.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{
    PlayerControls, PlayerError, PlayerEvent, PlayerEvents, PlayerFrame, PlayerHost, PlayerOrder,
    PlayerSetup, PlayerShown, PlayerSurface,
};

/// What a fake player was asked.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum FakeCall {
    Ordered(PlayerOrder),
    Placed(PlayerFrame),
    Shown(PlayerShown),
}

#[derive(Default)]
struct Memory {
    refusal: Option<PlayerError>,
    calls: RefCell<Vec<FakeCall>>,
    events: RefCell<Option<PlayerEvents>>,
    opened: Cell<usize>,
    open_now: Cell<usize>,
    most: Cell<usize>,
}

/// The component; its clones share their memory.
#[derive(Clone, Default)]
pub(crate) struct FakeHost(Rc<Memory>);

impl FakeHost {
    /// A system without a usable component.
    pub(crate) fn refusing(error: PlayerError) -> Self {
        Self(Rc::new(Memory {
            refusal: Some(error),
            ..Memory::default()
        }))
    }

    /// Players opened since the start.
    pub(crate) fn opened(&self) -> usize {
        self.0.opened.get()
    }

    /// Those not freed yet.
    pub(crate) fn open_now(&self) -> usize {
        self.0.open_now.get()
    }

    /// The most there ever was at once.
    pub(crate) fn most_at_once(&self) -> usize {
        self.0.most.get()
    }

    /// What was asked since the last call.
    pub(crate) fn take_calls(&self) -> Vec<FakeCall> {
        self.0.calls.take()
    }

    /// The page of the last player opened says this.
    pub(crate) fn say(&self, event: PlayerEvent) {
        if let Some(events) = &*self.0.events.borrow() {
            events(event);
        }
    }
}

impl PlayerHost for FakeHost {
    type Window = ();
    type Player = FakePlayer;

    fn support(&self) -> Result<(), PlayerError> {
        self.0.refusal.clone().map_or(Ok(()), Err)
    }

    fn open(
        &self,
        (): &(),
        _: &PlayerSetup,
        events: PlayerEvents,
    ) -> Result<FakePlayer, PlayerError> {
        self.support()?;
        let memory = &self.0;
        memory.opened.set(memory.opened.get() + 1);
        memory.open_now.set(memory.open_now.get() + 1);
        memory
            .most
            .set(memory.most.get().max(memory.open_now.get()));
        memory.events.replace(Some(events));
        Ok(FakePlayer(Rc::clone(memory)))
    }
}

/// A fake player; dropped, it is freed.
pub(crate) struct FakePlayer(Rc<Memory>);

impl PlayerControls for FakePlayer {
    fn order(&mut self, order: PlayerOrder) {
        self.0.calls.borrow_mut().push(FakeCall::Ordered(order));
    }
}

impl PlayerSurface for FakePlayer {
    fn place(&mut self, frame: PlayerFrame) {
        self.0.calls.borrow_mut().push(FakeCall::Placed(frame));
    }

    fn show(&mut self, shown: PlayerShown) {
        self.0.calls.borrow_mut().push(FakeCall::Shown(shown));
    }
}

impl Drop for FakePlayer {
    fn drop(&mut self) {
        self.0.open_now.set(self.0.open_now.get() - 1);
    }
}
