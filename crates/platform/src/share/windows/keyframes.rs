//! Pure encoder rules around keyframes: bounded output queue
//! that never lets through a frame whose reference was
//! dropped ([`Outbox`]), and monitoring of a requested keyframe that does not
//! come ([`KeyWatch`]).

use std::collections::VecDeque;

/// Frames given to the encoder after a keyframe request before declaring it
/// overdue (an asynchronous encoder is a few frames behind).
pub(super) const KEY_DEADLINE_FRAMES: u32 = 8;

/// Queue of encoded frames waiting to be returned (one per call).
///
/// Beyond its capacity, dropping only the oldest would break the
/// reference chain (it may be the IDR): the whole queue is emptied,
/// the following ordinary frames are refused until the next
/// keyframe, and a keyframe is requested ([`Outbox::take_key_request`]).
pub(super) struct Outbox<T> {
    pending: VecDeque<T>,
    capacity: usize,
    awaiting_key: bool,
    key_request: bool,
    /// Frames accepted since the start, and among them the keyframes.
    accepted: u64,
    keys: u64,
}

impl<T> Outbox<T> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            pending: VecDeque::new(),
            capacity: capacity.max(1),
            awaiting_key: false,
            key_request: false,
            accepted: 0,
            keys: 0,
        }
    }

    /// Stores an encoded frame; `is_key` if it is a keyframe.
    pub(super) fn push(&mut self, frame: T, is_key: bool) {
        if self.awaiting_key && !is_key {
            return;
        }
        if self.pending.len() >= self.capacity {
            self.pending.clear();
            if !is_key {
                self.awaiting_key = true;
                self.key_request = true;
                return;
            }
        }
        if is_key {
            self.awaiting_key = false;
            self.keys += 1;
        }
        self.accepted += 1;
        self.pending.push_back(frame);
    }

    /// Next frame to return.
    pub(super) fn pop(&mut self) -> Option<T> {
        self.pending.pop_front()
    }

    /// Is a keyframe to be forced (queue overflowed)? Reset to zero.
    pub(super) fn take_key_request(&mut self) -> bool {
        std::mem::take(&mut self.key_request)
    }

    /// Frames accepted since the start (to see whether a call
    /// produced any).
    pub(super) fn accepted(&self) -> u64 {
        self.accepted
    }

    /// Keyframes accepted since the start.
    pub(super) fn keys(&self) -> u64 {
        self.keys
    }

    /// Forgets everything (encoder reopened).
    pub(super) fn clear(&mut self) {
        self.pending.clear();
        self.awaiting_key = false;
    }
}

/// Verdict on a requested keyframe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyVerdict {
    /// Nothing expected, or still within time.
    Fine,
    /// No keyframe after [`KEY_DEADLINE_FRAMES`] frames: the encoder
    /// ignores the request, it must be reopened.
    Overdue,
}

/// Counts the frames given since a keyframe request.
#[derive(Debug, Default)]
pub(super) struct KeyWatch {
    since_request: Option<u32>,
}

impl KeyWatch {
    /// A keyframe was just requested (a request already in progress keeps
    /// its count).
    pub(super) fn requested(&mut self) {
        self.since_request.get_or_insert(0);
    }

    /// A keyframe came out.
    pub(super) fn key_seen(&mut self) {
        self.since_request = None;
    }

    /// A frame was just given to the encoder.
    pub(super) fn frame_given(&mut self) -> KeyVerdict {
        let Some(count) = self.since_request.as_mut() else {
            return KeyVerdict::Fine;
        };
        *count += 1;
        if *count > KEY_DEADLINE_FRAMES {
            self.since_request = None;
            KeyVerdict::Overdue
        } else {
            KeyVerdict::Fine
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_overflow_drops_everything_until_the_next_keyframe() {
        let mut outbox = Outbox::new(2);
        outbox.push("clé", true);
        outbox.push("p1", false);
        // Overflow: the whole queue is dropped, a keyframe requested.
        outbox.push("p2", false);
        assert_eq!(outbox.pop(), None);
        assert!(outbox.take_key_request());
        assert!(!outbox.take_key_request(), "requested only once");
        // The ordinary frames that follow reference the dropped IDR.
        outbox.push("p3", false);
        assert_eq!(outbox.pop(), None);
        outbox.push("clé 2", true);
        outbox.push("p4", false);
        assert_eq!(outbox.pop(), Some("clé 2"));
        assert_eq!(outbox.pop(), Some("p4"));
        assert_eq!((outbox.accepted(), outbox.keys()), (4, 2));
    }

    #[test]
    fn a_keyframe_that_overflows_the_queue_is_kept() {
        let mut outbox = Outbox::new(1);
        outbox.push("p1", false);
        outbox.push("clé", true);
        assert!(!outbox.take_key_request());
        assert_eq!(outbox.pop(), Some("clé"));
    }

    #[test]
    fn a_requested_keyframe_that_never_comes_is_overdue() {
        let mut watch = KeyWatch::default();
        assert_eq!(watch.frame_given(), KeyVerdict::Fine, "nothing requested");
        watch.requested();
        for _ in 0..KEY_DEADLINE_FRAMES {
            assert_eq!(watch.frame_given(), KeyVerdict::Fine);
        }
        // A new request does not reset the count.
        watch.requested();
        assert_eq!(watch.frame_given(), KeyVerdict::Overdue);
        assert_eq!(
            watch.frame_given(),
            KeyVerdict::Fine,
            "verdict returned once"
        );
        watch.requested();
        watch.frame_given();
        watch.key_seen();
        for _ in 0..=KEY_DEADLINE_FRAMES {
            assert_eq!(watch.frame_given(), KeyVerdict::Fine);
        }
    }
}
