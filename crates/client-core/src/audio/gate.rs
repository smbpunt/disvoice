//! Microphone gate (F20, F21, F102, F127, F447), pure function of the
//! processing thread and only judge of the microphone's opening: depending
//! on the activation mode, the key position and the 200 ms hold, it says
//! whether the voice may go out. Muted microphone, muted headset, cut by an
//! admin, announced cut and microphone test take precedence over the key.
//!
//! It also notes each passage from closed to open, at the change of state
//! and not at the next block: a cut and its lifting that arrive in the same
//! step are still a reopening, before which nothing may go out (F447).

use super::settings::{Activation, MuteState};
use crate::input::KeyPosition;

/// Hold after the key is released, in 10 ms blocks (200 ms).
pub(crate) const RELEASE_BLOCKS: u32 = 20;

/// Microphone cut by an admin (F108), decided by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AdminMute {
    /// No cut.
    #[default]
    Free,
    /// Microphone muted by an admin: nothing goes out, whatever the key.
    Muted,
}

/// Microphone test in progress (F127): nothing goes to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Testing {
    Off,
    On,
}

/// Cut announced outside the application engine's loop, whose result is not
/// known yet (F447): closed while waiting for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnnouncedCut {
    None,
    Pending,
}

/// Decision for a 10 ms block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transmit {
    /// Nothing goes out, and we are not speaking.
    Closed,
    /// Voice detection decides (voice activation).
    ByVoice,
    /// Everything goes out (push-to-talk pressed or within its hold).
    Open,
}

/// The microphone has just passed from closed to open: what was captured
/// before must not go out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Opening;

/// A cut has just been lifted entirely, or the microphone has opened: the
/// next closing will be another cut (F444).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NewCut;

/// Why nobody receives my voice, when I may not have noticed (F442). The
/// other reasons are chosen with full knowledge: headset muted, microphone
/// test.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Silenced {
    /// Microphone muted, by me or by an admin.
    Muted,
    /// Push-to-talk key not pressed, its hold over.
    KeyUp,
}

/// Microphone gate.
#[derive(Debug, Clone)]
pub(crate) struct MicGate {
    activation: Activation,
    mute: MuteState,
    admin: AdminMute,
    testing: Testing,
    announced: AnnouncedCut,
    key: KeyPosition,
    /// Blocks remaining open after the key is released.
    hold: u32,
    /// Opening not yet taken into account by the chain.
    opening: Option<Opening>,
    /// New cut not yet taken into account by the chain.
    new_cut: Option<NewCut>,
}

impl MicGate {
    /// Gate of a chain that starts, with the closing already known; open, its
    /// start counts as an opening.
    pub(crate) fn new(activation: Activation, mute: MuteState, admin: AdminMute) -> Self {
        let mut gate = Self {
            activation,
            mute,
            admin,
            testing: Testing::Off,
            announced: AnnouncedCut::None,
            key: KeyPosition::Up,
            hold: 0,
            opening: None,
            new_cut: None,
        };
        gate.restart();
        gate
    }

    pub(crate) fn set_activation(&mut self, activation: Activation) {
        self.change(|gate| {
            gate.activation = activation;
            gate.hold = 0;
        });
    }

    pub(crate) fn set_mute(&mut self, mute: MuteState) {
        self.change(|gate| gate.mute = mute);
    }

    pub(crate) fn set_admin(&mut self, admin: AdminMute) {
        self.change(|gate| gate.admin = admin);
    }

    pub(crate) fn set_testing(&mut self, testing: Testing) {
        self.change(|gate| gate.testing = testing);
    }

    pub(crate) fn set_announced(&mut self, announced: AnnouncedCut) {
        self.change(|gate| gate.announced = announced);
    }

    pub(crate) fn set_key(&mut self, key: KeyPosition) {
        self.change(|gate| gate.key = key);
    }

    /// The captured signal starts again (new microphone): open, the gate
    /// treats it as an opening.
    pub(crate) fn restart(&mut self) {
        if self.is_open() {
            self.opening = Some(Opening);
        }
    }

    /// Opening since the last call.
    pub(crate) fn take_opening(&mut self) -> Option<Opening> {
        self.opening.take()
    }

    /// End of a cut since the last call: whatever closes the microphone now
    /// is another one. A cause added to another ends nothing.
    pub(crate) fn take_new_cut(&mut self) -> Option<NewCut> {
        self.new_cut.take()
    }

    /// Why nobody receives my voice, if there is something to warn me of.
    pub(crate) fn silenced(&self) -> Option<Silenced> {
        if self.mute == MuteState::Deafened || self.testing == Testing::On {
            None
        } else if self.cut() {
            Some(Silenced::Muted)
        } else if self.activation == Activation::PushToTalk && !self.key_opens() {
            Some(Silenced::KeyUp)
        } else {
            None
        }
    }

    /// Is a priority cut in progress?
    pub(crate) fn blocked(&self) -> bool {
        self.cut() || self.testing == Testing::On || self.announced == AnnouncedCut::Pending
    }

    /// Microphone or headset muted, or cut by an admin.
    fn cut(&self) -> bool {
        !self.mute.transmits() || self.admin == AdminMute::Muted
    }

    /// Decision for the next block.
    pub(crate) fn next_block(&mut self) -> Transmit {
        if !self.is_open() {
            return Transmit::Closed;
        }
        match (self.activation, self.key) {
            (Activation::Voice, _) => Transmit::ByVoice,
            (Activation::PushToTalk, KeyPosition::Down) => {
                self.hold = RELEASE_BLOCKS;
                Transmit::Open
            }
            (Activation::PushToTalk, KeyPosition::Up) => {
                self.hold = self.hold.saturating_sub(1);
                Transmit::Open
            }
        }
    }

    /// May a voice go out? Voice activation under its threshold sends
    /// nothing either, but the microphone is not closed.
    fn is_open(&self) -> bool {
        !self.blocked()
            && match self.activation {
                Activation::Voice => true,
                Activation::PushToTalk => self.key_opens(),
            }
    }

    /// Push-to-talk key pressed, or within its hold.
    fn key_opens(&self) -> bool {
        self.key == KeyPosition::Down || self.hold > 0
    }

    /// Applies a change of state and notes the opening it causes.
    fn change(&mut self, apply: impl FnOnce(&mut Self)) {
        let (was_open, was_cut) = (self.is_open(), self.cut());
        apply(self);
        if self.blocked() {
            // Lifting the cut, key released, does not reopen the microphone.
            self.hold = 0;
        }
        if !was_open {
            self.restart();
        }
        if (self.is_open() && !was_open) || (was_cut && !self.cut()) {
            self.new_cut = Some(NewCut);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyPosition::{Down, Up};

    fn ptt() -> MicGate {
        MicGate::new(Activation::PushToTalk, MuteState::Open, AdminMute::Free)
    }

    /// One block with the key in `key`.
    fn update(gate: &mut MicGate, key: KeyPosition) -> Transmit {
        gate.set_key(key);
        gate.next_block()
    }

    /// Passes `blocks` blocks with the key in `key`.
    fn run(gate: &mut MicGate, key: KeyPosition, blocks: u32) -> Vec<Transmit> {
        (0..blocks).map(|_| update(gate, key)).collect()
    }

    /// F102: push-to-talk gate table: closed without a press,
    /// open on press, still 200 ms after the release.
    #[test]
    fn push_to_talk_opens_on_press_and_closes_200_ms_after_release() {
        let mut gate = ptt();
        assert!(
            run(&mut gate, Up, 50)
                .iter()
                .all(|t| *t == Transmit::Closed)
        );
        assert!(
            run(&mut gate, Down, 30)
                .iter()
                .all(|t| *t == Transmit::Open)
        );
        let after = run(&mut gate, Up, RELEASE_BLOCKS + 5);
        assert!(
            after[..RELEASE_BLOCKS as usize]
                .iter()
                .all(|t| *t == Transmit::Open)
        );
        assert!(
            after[RELEASE_BLOCKS as usize..]
                .iter()
                .all(|t| *t == Transmit::Closed)
        );
    }

    #[test]
    fn a_new_press_during_the_hold_restarts_it() {
        let mut gate = ptt();
        run(&mut gate, Down, 1);
        run(&mut gate, Up, RELEASE_BLOCKS - 1);
        assert_eq!(update(&mut gate, Down), Transmit::Open);
        let after = run(&mut gate, Up, RELEASE_BLOCKS + 1);
        assert_eq!(after.iter().filter(|t| **t == Transmit::Open).count(), 20);
    }

    /// F20: in voice activation, voice detection decides, the key
    /// has no effect.
    #[test]
    fn voice_activation_ignores_the_key() {
        let mut gate = MicGate::new(Activation::Voice, MuteState::Open, AdminMute::Free);
        assert_eq!(update(&mut gate, Up), Transmit::ByVoice);
        assert_eq!(update(&mut gate, Down), Transmit::ByVoice);
        gate.set_activation(Activation::PushToTalk);
        assert_eq!(update(&mut gate, Up), Transmit::Closed);
    }

    /// F102: muted microphone, muted headset, cut by an admin (and microphone
    /// test, F127) take precedence over the key, and lifting them does not reopen a
    /// microphone whose key is released.
    #[test]
    fn mutes_and_the_mic_test_take_priority_over_the_key() {
        type Block = fn(&mut MicGate);
        let blocks: [(Block, Block); 5] = [
            (
                |g| g.set_mute(MuteState::MicMuted),
                |g| g.set_mute(MuteState::Open),
            ),
            (
                |g| g.set_mute(MuteState::Deafened),
                |g| g.set_mute(MuteState::Open),
            ),
            (
                |g| g.set_admin(AdminMute::Muted),
                |g| g.set_admin(AdminMute::Free),
            ),
            (
                |g| g.set_testing(Testing::On),
                |g| g.set_testing(Testing::Off),
            ),
            (
                |g| g.set_announced(AnnouncedCut::Pending),
                |g| g.set_announced(AnnouncedCut::None),
            ),
        ];
        for (block, unblock) in blocks {
            for activation in Activation::ALL {
                let mut gate = MicGate::new(activation, MuteState::Open, AdminMute::Free);
                run(&mut gate, Down, 5);
                block(&mut gate);
                assert!(gate.blocked());
                assert_eq!(update(&mut gate, Down), Transmit::Closed);
                assert_eq!(update(&mut gate, Up), Transmit::Closed);
                unblock(&mut gate);
                assert!(!gate.blocked());
                let expected = match activation {
                    Activation::Voice => Transmit::ByVoice,
                    Activation::PushToTalk => Transmit::Closed,
                };
                assert_eq!(update(&mut gate, Up), expected);
            }
        }
    }
    /// F447: the opening is noted at the change of state, even when the cut
    /// and its lifting leave no block between them; a gate that stays open or
    /// closed notes nothing.
    #[test]
    fn every_passage_from_closed_to_open_is_an_opening() {
        let mut gate = MicGate::new(Activation::Voice, MuteState::Open, AdminMute::Free);
        assert_eq!(gate.take_opening(), Some(Opening), "chain start");
        gate.set_key(Down);
        gate.set_mute(MuteState::Open);
        assert_eq!(gate.take_opening(), None);
        gate.set_mute(MuteState::MicMuted);
        assert_eq!(gate.take_opening(), None);
        gate.set_mute(MuteState::Open);
        assert_eq!(gate.take_opening(), Some(Opening));
        gate.set_admin(AdminMute::Muted);
        gate.set_announced(AnnouncedCut::Pending);
        gate.set_admin(AdminMute::Free);
        assert_eq!(gate.take_opening(), None, "still held by the other cut");
        gate.set_announced(AnnouncedCut::None);
        assert_eq!(gate.take_opening(), Some(Opening));
        gate.restart();
        assert_eq!(gate.take_opening(), Some(Opening), "new microphone");

        gate.set_activation(Activation::PushToTalk);
        assert_eq!(gate.take_opening(), None, "key still held");
        gate.set_key(Up);
        gate.set_key(Down);
        assert_eq!(gate.take_opening(), Some(Opening), "pressed again");
        run(&mut gate, Down, 1);
        run(&mut gate, Up, 5);
        gate.set_key(Down);
        assert_eq!(gate.take_opening(), None, "within the hold");
    }

    /// F447: a chain that starts closed is closed from its first block, and
    /// its start is not an opening.
    #[test]
    fn a_gate_built_closed_never_opens_by_itself() {
        let closed = [
            (Activation::Voice, MuteState::MicMuted, AdminMute::Free),
            (Activation::Voice, MuteState::Deafened, AdminMute::Free),
            (Activation::Voice, MuteState::Open, AdminMute::Muted),
            (Activation::PushToTalk, MuteState::Open, AdminMute::Free),
        ];
        for (activation, mute, admin) in closed {
            let mut gate = MicGate::new(activation, mute, admin);
            assert_eq!(gate.next_block(), Transmit::Closed);
            gate.restart();
            assert_eq!(gate.take_opening(), None);
        }
    }
}
