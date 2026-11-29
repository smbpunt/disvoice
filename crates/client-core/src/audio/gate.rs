//! Porte du micro (F20, F21, F102, F127), fonction pure du thread de
//! traitement : selon le mode d'activation, la position de la touche et le
//! maintien de 200 ms, elle dit si la voix peut partir. Micro coupé, casque
//! coupé, coupure par un admin et test du micro passent avant la touche.

use super::input::KeyPosition;
use super::settings::{Activation, MuteState};

/// Maintien après le relâchement de la touche, en blocs de 10 ms (200 ms).
pub(crate) const RELEASE_BLOCKS: u32 = 20;

/// Coupure du micro par un admin (F108), décidée par le serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum AdminMute {
    /// Pas de coupure.
    #[default]
    Free,
    /// Micro coupé par un admin : rien ne part, quelle que soit la touche.
    Muted,
}

/// Test du micro en cours (F127) : rien ne part au serveur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Testing {
    Off,
    On,
}

/// Décision pour un bloc de 10 ms.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Transmit {
    /// Rien ne part, et l'on ne parle pas.
    Closed,
    /// La détection de voix décide (activation vocale).
    ByVoice,
    /// Tout part (push-to-talk enfoncé ou dans son maintien).
    Open,
}

/// Porte du micro.
#[derive(Debug, Clone)]
pub(crate) struct MicGate {
    activation: Activation,
    mute: MuteState,
    admin: AdminMute,
    testing: Testing,
    /// Blocs restant ouverts après le relâchement de la touche.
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

    /// Une coupure prioritaire est-elle en cours ?
    pub(crate) fn blocked(&self) -> bool {
        !self.mute.transmits() || self.admin == AdminMute::Muted || self.testing == Testing::On
    }

    /// Décision pour le bloc suivant, la touche étant dans `key`.
    pub(crate) fn update(&mut self, key: KeyPosition) -> Transmit {
        if self.blocked() {
            // Lever la coupure, touche relâchée, ne rouvre pas le micro.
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

    /// Fait passer `blocks` blocs avec la touche dans `key`.
    fn run(gate: &mut MicGate, key: KeyPosition, blocks: u32) -> Vec<Transmit> {
        (0..blocks).map(|_| gate.update(key)).collect()
    }

    /// F102 : table de la porte en push-to-talk : fermée sans appui,
    /// ouverte à l'appui, encore 200 ms après le relâchement.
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

    /// F20 : en activation vocale, la détection de voix décide, la touche
    /// est sans effet.
    #[test]
    fn voice_activation_ignores_the_key() {
        let mut gate = MicGate::new(Activation::Voice, MuteState::Open);
        assert_eq!(gate.update(Up), Transmit::ByVoice);
        assert_eq!(gate.update(Down), Transmit::ByVoice);
        gate.set_activation(Activation::PushToTalk);
        assert_eq!(gate.update(Up), Transmit::Closed);
    }

    /// F102 : micro coupé, casque coupé, coupure par un admin (et test du
    /// micro, F127) passent avant la touche, et leur levée ne rouvre pas un
    /// micro dont la touche est relâchée.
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
