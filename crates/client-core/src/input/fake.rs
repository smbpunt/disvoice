//! Test listener: the test presses and releases by hand, or makes the
//! listening get refused.

use std::sync::{Arc, Mutex, MutexGuard};

use super::{
    InputBinding, InputError, InputEvent, InputListener, InputSink, Refusals, ShortcutLine,
    WatchList,
};

/// Test listener, shared between the engine and the test.
#[derive(Clone, Default)]
pub(crate) struct FakeInput {
    shared: Arc<Mutex<FakeInputState>>,
}

#[derive(Default)]
struct FakeInputState {
    watched: Option<(WatchList, InputSink)>,
    refusal: Option<InputError>,
}

impl FakeInput {
    /// Listener that always refuses all lines, with this error.
    pub(crate) fn refusing(error: InputError) -> Self {
        let fake = Self::default();
        fake.state().refusal = Some(error);
        fake
    }

    fn state(&self) -> MutexGuard<'_, FakeInputState> {
        self.shared
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Touche de push-to-talk suivie.
    pub(crate) fn watched(&self) -> Option<InputBinding> {
        self.state()
            .watched
            .as_ref()
            .and_then(|(list, _)| list.push_to_talk.clone())
    }

    /// Everything that is tracked.
    pub(crate) fn watching(&self) -> Option<WatchList> {
        self.state().watched.as_ref().map(|(list, _)| list.clone())
    }

    /// Makes the next listens get refused (or accepted).
    #[cfg_attr(not(feature = "audio"), allow(dead_code))]
    pub(crate) fn set_refusal(&self, refusal: Option<InputError>) {
        self.state().refusal = refusal;
    }

    /// The system removes the current listener (permission revoked): everything
    /// is released, as the contract requires.
    pub(crate) fn lose(&self) {
        if let Some((_, sink)) = self.state().watched.take() {
            sink.release_all();
        }
    }

    /// Presses (or releases) the tracked push-to-talk key, as the
    /// system would.
    pub(crate) fn send(&self, event: InputEvent) {
        self.send_line(ShortcutLine::PushToTalk, event);
    }

    /// Presses (or releases) a tracked line, as the system would.
    pub(crate) fn send_line(&self, line: ShortcutLine, event: InputEvent) {
        if let Some((list, sink)) = &self.state().watched
            && list.lines().any(|watched| watched == line)
        {
            sink.apply(line, event);
        }
    }
}

impl InputListener for FakeInput {
    fn watch(&mut self, list: &WatchList, sink: InputSink) -> Refusals {
        self.lose();
        let mut state = self.state();
        if let Some(error) = &state.refusal {
            return list.lines().map(|line| (line, error.clone())).collect();
        }
        state.watched = Some((list.clone(), sink));
        Refusals::new()
    }

    fn unwatch(&mut self) {
        self.lose();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::{MicKeys, MouseButton, ShortcutAction, Shortcuts};

    #[test]
    fn the_fake_listener_writes_the_watched_lines() {
        let mut fake = FakeInput::default();
        let keys = MicKeys::new();
        let key = keys.push_to_talk.clone();
        let (sink, mut hits) = InputSink::new(keys);
        let binding = InputBinding::Mouse(MouseButton::Forward);
        let list = WatchList {
            push_to_talk: Some(binding.clone()),
            priority_speaker: None,
            mic: Shortcuts::default().mic,
            deafen: None,
        };
        assert_eq!(fake.watch(&list, sink.clone()), Refusals::new());
        assert_eq!(fake.watched(), Some(binding));
        fake.send(InputEvent::Pressed);
        assert!(key.is_down());
        fake.send_line(
            ShortcutLine::Toggle(ShortcutAction::ToggleMic),
            InputEvent::Pressed,
        );
        assert_eq!(hits.try_recv(), Ok(ShortcutAction::ToggleMic));
        // The headset is not tracked: nothing.
        fake.send_line(
            ShortcutLine::Toggle(ShortcutAction::ToggleDeafen),
            InputEvent::Pressed,
        );
        assert!(hits.try_recv().is_err());
        fake.unwatch();
        assert_eq!(fake.watching(), None);
        assert!(!key.is_down(), "released on stop");

        let mut refusing = FakeInput::refusing(InputError::PermissionDenied);
        assert_eq!(
            refusing.watch(&list, sink),
            vec![
                (ShortcutLine::PushToTalk, InputError::PermissionDenied),
                (
                    ShortcutLine::Toggle(ShortcutAction::ToggleMic),
                    InputError::PermissionDenied
                ),
            ]
        );
    }
}
