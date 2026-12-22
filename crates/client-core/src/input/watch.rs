//! What the system listener tracks ([`WatchList`]) and where it writes
//! ([`InputSink`]): the push-to-talk key state, read by the audio
//! chain, and one press per shortcut, passed to the application engine.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::mpsc;

use super::shortcut::{Shortcut, ShortcutAction, ShortcutLine};
use super::{InputBinding, InputError, InputEvent, KeyState};
use crate::cut::CutTicket;

/// Keys and shortcuts to track at the same time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WatchList {
    /// Push-to-talk key (F100), tracked as pressed or released.
    pub push_to_talk: Option<InputBinding>,
    /// Microphone shortcut (F143), one press at a time.
    pub mic: Option<Shortcut>,
    /// Headset shortcut (F143), one press at a time.
    pub deafen: Option<Shortcut>,
}

impl WatchList {
    /// Nothing to track?
    pub fn is_empty(&self) -> bool {
        self.push_to_talk.is_none() && self.mic.is_none() && self.deafen.is_none()
    }

    /// Tracked shortcut of an action.
    pub fn shortcut(&self, action: ShortcutAction) -> Option<&Shortcut> {
        match action {
            ShortcutAction::ToggleMic => self.mic.as_ref(),
            ShortcutAction::ToggleDeafen => self.deafen.as_ref(),
        }
    }

    /// Shortcuts to track, with their action.
    pub fn shortcuts(&self) -> impl Iterator<Item = (ShortcutAction, &Shortcut)> {
        ShortcutAction::ALL
            .into_iter()
            .filter_map(|action| Some((action, self.shortcut(action)?)))
    }

    /// Lignes suivies.
    pub fn lines(&self) -> impl Iterator<Item = ShortcutLine> {
        ShortcutLine::ALL.into_iter().filter(|line| match line {
            ShortcutLine::PushToTalk => self.push_to_talk.is_some(),
            ShortcutLine::Toggle(action) => self.shortcut(*action).is_some(),
        })
    }
}

/// Lines that the listener could not track, with the reason; the others
/// are tracked.
pub type Refusals = Vec<(ShortcutLine, InputError)>;

/// Where the listener writes: the position of the push-to-talk key, and the
/// presses on the shortcuts. A held shortcut (automatic keyboard repeat,
/// or several "pressed" in a row) counts only once, until its
/// release.
#[derive(Debug, Clone)]
pub struct InputSink {
    key: KeyState,
    /// Raccourci tenu, par action (micro, casque).
    held: Arc<[AtomicBool; 2]>,
    hits: mpsc::UnboundedSender<ShortcutAction>,
    /// One ticket per press not yet settled, in order (F447): a press may
    /// cut the microphone, which stays closed until the application engine
    /// has handled it.
    unsettled: Arc<Mutex<VecDeque<CutTicket>>>,
}

impl InputSink {
    /// Writes into `key` for push-to-talk; the presses on the
    /// shortcuts arrive in the returned receiver.
    pub fn new(key: KeyState) -> (Self, mpsc::UnboundedReceiver<ShortcutAction>) {
        let (hits, received) = mpsc::unbounded_channel();
        let sink = Self {
            key,
            held: Arc::new([AtomicBool::new(false), AtomicBool::new(false)]),
            hits,
            unsettled: Arc::default(),
        };
        (sink, received)
    }

    /// Takes a press or a release of the line into account.
    pub fn apply(&self, line: ShortcutLine, event: InputEvent) {
        match line {
            ShortcutLine::PushToTalk => self.key.apply(event),
            ShortcutLine::Toggle(action) => {
                let down = event == InputEvent::Pressed;
                let was_down = self.held(action).swap(down, Ordering::AcqRel);
                if down && !was_down {
                    self.unsettled().push_back(self.key.cuts().announce());
                    if self.hits.send(action).is_err() {
                        // Engine stopped: the press is lost.
                        self.unsettled().clear();
                    }
                }
            }
        }
    }

    /// Is the line held? Read for the listeners'
    /// safeguard.
    pub fn is_down(&self, line: ShortcutLine) -> bool {
        match line {
            ShortcutLine::PushToTalk => self.key.is_down(),
            ShortcutLine::Toggle(action) => self.held(action).load(Ordering::Acquire),
        }
    }

    /// End of listening: everything is released.
    pub fn release_all(&self) {
        for line in ShortcutLine::ALL {
            self.apply(line, InputEvent::Released);
        }
    }

    /// The oldest press has been handled: its result is known to the audio
    /// chain.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn press_settled(&self) {
        self.unsettled().pop_front();
    }

    /// Forgets the presses that nobody will handle, except the `kept` oldest.
    #[cfg_attr(not(feature = "share"), allow(dead_code))]
    pub(crate) fn forget_presses(&self, kept: usize) {
        self.unsettled().truncate(kept);
    }

    fn unsettled(&self) -> MutexGuard<'_, VecDeque<CutTicket>> {
        self.unsettled
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn held(&self, action: ShortcutAction) -> &AtomicBool {
        match action {
            ShortcutAction::ToggleMic => &self.held[0],
            ShortcutAction::ToggleDeafen => &self.held[1],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{KeyName, Modifiers, MouseButton};

    /// F145: a held shortcut counts only once per press, even if
    /// the system repeats the press while the key is held.
    #[test]
    fn a_held_shortcut_counts_once_per_press() {
        let (sink, mut hits) = InputSink::new(KeyState::new());
        let mic = ShortcutLine::Toggle(ShortcutAction::ToggleMic);
        for _ in 0..3 {
            sink.apply(mic, InputEvent::Pressed);
        }
        assert!(sink.is_down(mic));
        assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
        assert!(hits.try_recv().is_err(), "un seul appui");
        sink.apply(mic, InputEvent::Released);
        sink.apply(mic, InputEvent::Pressed);
        assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
        sink.release_all();
        assert!(!sink.is_down(mic));
        assert!(hits.try_recv().is_err(), "releasing is not a press");
    }

    /// Push-to-talk writes its position, with no press passed on.
    #[test]
    fn the_push_to_talk_writes_its_position() {
        let key = KeyState::new();
        let (sink, mut hits) = InputSink::new(key.clone());
        sink.apply(ShortcutLine::PushToTalk, InputEvent::Pressed);
        assert!(key.is_down() && sink.is_down(ShortcutLine::PushToTalk));
        sink.release_all();
        assert!(!key.is_down());
        assert!(hits.try_recv().is_err());
    }

    #[test]
    fn the_list_names_its_lines() {
        assert!(WatchList::default().is_empty());
        let list = WatchList {
            push_to_talk: Some(InputBinding::Mouse(MouseButton::Back)),
            mic: None,
            deafen: Shortcut::new(
                InputBinding::Key(KeyName::new("d").unwrap()),
                Modifiers::NONE,
            )
            .ok(),
        };
        assert!(!list.is_empty());
        assert_eq!(
            list.lines().collect::<Vec<_>>(),
            [
                ShortcutLine::PushToTalk,
                ShortcutLine::Toggle(ShortcutAction::ToggleDeafen)
            ]
        );
    }
}
