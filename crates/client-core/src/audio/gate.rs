//! Microphone gate (F20, F21, F102, F127), pure function of the processing
//! thread: depending on the activation mode, the key position and the
//! 200 ms hold, it says whether the voice may go out. Muted microphone, muted
//! headset, cut by an admin and microphone test take precedence over the key.

use super::settings::{Activation, MuteState};
use crate::input::KeyPosition;

/// Hold after the key is released, in 10 ms blocks (200 ms).
pub(crate) const RELEASE_BLOCKS: u32 = 20;

/// Microphone cut by an admin (F108), decided by the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AdminMute {
    /// Pas de coupure.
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

/// Microphone gate.
#[derive(Debug, Clone)]
pub(crate) struct MicGate {
    activation: Activation,
    mute: MuteState,
    admin: AdminMute,
    testing: Testing,
    /// Blocks remaining open after the key is released.
    hold: u32,
}

impl MicGate {
    pub(crate) fn new(activation: Activation, mute: MuteState) -> Self {
        Self {
            activation,
            mute,
            admin: AdminMute::Free,
            testing: Testing::Off,
            hold: 0,
        }
    }

    pub(crate) fn set_activation(&mut self, activation: Activation) {
        self.activation = activation;
        self.hold = 0;
    }

    pub(crate) fn set_mute(&mut self, mute: MuteState) {
        self.mute = mute;
    }

    pub(crate) fn set_admin(&mut self, admin: AdminMute) {
        self.admin = admin;
    }

    pub(crate) fn set_testing(&mut self, testing: Testing) {
        self.testing = testing;
    }

    /// Is a priority cut in progress?
    pub(crate) fn blocked(&self) -> bool {
        !self.mute.transmits() || self.admin == AdminMute::Muted || self.testing == Testing::On
    }

    /// Decision for the next block, the key being in `key`.
    pub(crate) fn update(&mut self, key: KeyPosition) -> Transmit {
        if self.blocked() {
            // Lifting the cut, key released, does not reopen the microphone.
            self.hold = 0;
            return Transmit::Closed;
        }
        match (self.activation, key) {
            (Activation::Voice, _) => Transmit::ByVoice,
            (Activation::PushToTalk, KeyPosition::Down) => {
                self.hold = RELEASE_BLOCKS;
                Transmit::Open
            }
            (Activation::PushToTalk, KeyPosition::Up) if self.hold > 0 => {
                self.hold -= 1;
                Transmit::Open
            }
            (Activation::PushToTalk, KeyPosition::Up) => Transmit::Closed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use KeyPosition::{Down, Up};

    fn ptt() -> MicGate {
        MicGate::new(Activation::PushToTalk, MuteState::Open)
    }

    /// Passes `blocks` blocks with the key in `key`.
    fn run(gate: &mut MicGate, key: KeyPosition, blocks: u32) -> Vec<Transmit> {
        (0..blocks).map(|_| gate.update(key)).collect()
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
        assert_eq!(gate.update(Down), Transmit::Open);
        let after = run(&mut gate, Up, RELEASE_BLOCKS + 1);
        assert_eq!(after.iter().filter(|t| **t == Transmit::Open).count(), 20);
    }

    /// F20: in voice activation, voice detection decides, the key
    /// has no effect.
    #[test]
    fn voice_activation_ignores_the_key() {
        let mut gate = MicGate::new(Activation::Voice, MuteState::Open);
        assert_eq!(gate.update(Up), Transmit::ByVoice);
        assert_eq!(gate.update(Down), Transmit::ByVoice);
        gate.set_activation(Activation::PushToTalk);
        assert_eq!(gate.update(Up), Transmit::Closed);
    }

    /// F102: muted microphone, muted headset, cut by an admin (and microphone
    /// test, F127) take precedence over the key, and lifting them does not reopen a
    /// microphone whose key is released.
    #[test]
    fn mutes_and_the_mic_test_take_priority_over_the_key() {
        type Block = fn(&mut MicGate);
        let blocks: [(Block, Block); 4] = [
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
        ];
        for (block, unblock) in blocks {
            for activation in Activation::ALL {
                let mut gate = MicGate::new(activation, MuteState::Open);
                run(&mut gate, Down, 5);
                block(&mut gate);
                assert!(gate.blocked());
                assert_eq!(gate.update(Down), Transmit::Closed);
                assert_eq!(gate.update(Up), Transmit::Closed);
                unblock(&mut gate);
                assert!(!gate.blocked());
                let expected = match activation {
                    Activation::Voice => Transmit::ByVoice,
                    Activation::PushToTalk => Transmit::Closed,
                };
                assert_eq!(gate.update(Up), expected);
            }
        }
    }
}
