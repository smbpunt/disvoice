//! Microphone gate (F20, F21, F102, F127, F447), pure function of the
//! processing thread and only judge of the microphone's opening: depending
//! on the activation mode, the position of the two keys (push-to-talk, and
//! priority speaker in any mode, F430) and their 200 ms hold, it says
//! whether the voice may go out. Muted microphone, muted headset, cut by an
//! admin, announced cut and microphone test take precedence over the keys.
//!
//! It also notes each passage from closed to open, at the change of state
//! and not at the next block: a cut and its lifting that arrive in the same
//! step are still a reopening, before which nothing may go out (F447).

mod priority;

use super::settings::{Activation, MuteState};
use crate::input::KeyPosition;
use priority::PriorityKey;
pub(crate) use priority::{PriorityRight, PriorityVoice};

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

impl AnnouncedCut {
    pub(crate) fn of(pending: bool) -> Self {
        if pending { Self::Pending } else { Self::None }
    }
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
    /// Everything goes out, opened by the priority speaker key, pressed or
    /// within its hold (F430).
    Priority,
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
    /// Push-to-talk mode, and neither key pressed nor within its hold.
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
    push_to_talk: KeyPosition,
    /// Blocks remaining open after the push-to-talk key is released.
    hold: u32,
    priority: PriorityKey,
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
            push_to_talk: KeyPosition::Up,
            hold: 0,
            priority: PriorityKey::new(),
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

    pub(crate) fn set_push_to_talk(&mut self, key: KeyPosition) {
        self.change(|gate| gate.push_to_talk = key);
    }

    pub(crate) fn set_priority_speaker(&mut self, key: KeyPosition) {
        self.change(|gate| gate.priority.set_position(key));
    }

    pub(crate) fn set_priority_right(&mut self, right: PriorityRight) {
        self.change(|gate| gate.priority.set_right(right));
    }

    /// Loss of the right announced, not applied yet: only the priority
    /// speaker key is concerned.
    pub(crate) fn set_priority_loss(&mut self, announced: AnnouncedCut) {
        self.change(|gate| gate.priority.set_loss(announced));
    }

    /// The microphone delivers nothing any more: the holds of the released
    /// keys, counted in blocks, would never end.
    pub(crate) fn end_holds(&mut self) {
        self.change(|gate| {
            gate.hold = 0;
            gate.priority.end_hold();
        });
    }

    /// Is the priority speaker key holding the microphone open, and does the
    /// server have to know it?
    pub(crate) fn priority_voice(&self) -> PriorityVoice {
        self.priority.voice()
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

    /// Does the microphone serve nothing at all, not even to warn me of a lost
    /// voice? Headset muted, outside the microphone test.
    pub(crate) fn useless(&self) -> bool {
        self.mute == MuteState::Deafened && self.testing == Testing::Off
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
        let by_priority = self.priority.opens();
        self.priority.pass_block();
        self.hold = match self.push_to_talk {
            KeyPosition::Down => RELEASE_BLOCKS,
            KeyPosition::Up => self.hold.saturating_sub(1),
        };
        if by_priority {
            return Transmit::Priority;
        }
        match self.activation {
            Activation::Voice => Transmit::ByVoice,
            Activation::PushToTalk => Transmit::Open,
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

    /// Push-to-talk or priority speaker key pressed, or within its hold.
    fn key_opens(&self) -> bool {
        self.push_to_talk == KeyPosition::Down || self.hold > 0 || self.priority.opens()
    }

    /// Applies a change of state and notes the opening it causes.
    fn change(&mut self, apply: impl FnOnce(&mut Self)) {
        let (was_open, was_cut) = (self.is_open(), self.cut());
        apply(self);
        if self.blocked() {
            // Lifting the cut, key released, does not reopen the microphone.
            self.hold = 0;
        }
        self.priority.settle(self.blocked());
        if !was_open {
            self.restart();
        }
        if (self.is_open() && !was_open) || (was_cut && !self.cut()) {
            self.new_cut = Some(NewCut);
        }
    }
}

#[cfg(test)]
mod tests;
