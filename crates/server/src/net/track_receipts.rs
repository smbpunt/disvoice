//! Proof that the client has read the `voice_track` it was sent. A
//! WebSocket is ordered: a ping sent right after a `voice_track` comes back
//! once the client has read both. The voice task waits for it before sending
//! a voice on a track that carried another one.

use std::collections::VecDeque;

use disvoice_protocol::MediaId;
use tokio_tungstenite::tungstenite::Bytes;

/// Pings a client may leave unanswered. A session that answers none, while
/// members come and go, does not make this list grow without end.
const MAX_UNREAD: usize = 1024;

/// Too many pings without a pong: the client breaks RFC 6455.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("{MAX_UNREAD} pings without a pong")]
pub(crate) struct Unanswered;

/// Tracks announced to the client of a session and not known to be read.
#[derive(Debug, Default)]
pub(crate) struct TrackReceipts {
    /// Pings sent; each carries its number.
    sent: u64,
    /// Tracks of the last pings, in order.
    unread: VecDeque<MediaId>,
}

impl TrackReceipts {
    /// The `voice_track` of `mid` was sent; returns the payload of the ping
    /// that must follow it.
    pub(crate) fn announced(&mut self, mid: MediaId) -> Result<Bytes, Unanswered> {
        if self.unread.len() >= MAX_UNREAD {
            return Err(Unanswered);
        }
        self.unread.push_back(mid);
        self.sent += 1;
        Ok(Bytes::copy_from_slice(&self.sent.to_be_bytes()))
    }

    /// Tracks known to be read by this pong. It also stands for the earlier
    /// pings: a client may answer only the last one (RFC 6455, 5.5.3). A pong
    /// that matches no ping reads nothing; a false one harms only its sender.
    pub(crate) fn answered(&mut self, payload: &[u8]) -> Vec<MediaId> {
        let number = payload.try_into().map(u64::from_be_bytes);
        let Some(later) = number.ok().and_then(|n| self.sent.checked_sub(n)) else {
            return Vec::new();
        };
        let later = usize::try_from(later).unwrap_or(usize::MAX);
        let read = self.unread.len().saturating_sub(later);
        self.unread.drain(..read).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mid(name: &str) -> MediaId {
        MediaId::new(name).unwrap()
    }

    #[test]
    fn a_pong_reads_its_track_and_the_earlier_ones() {
        let mut receipts = TrackReceipts::default();
        receipts.announced(mid("a")).unwrap();
        let second = receipts.announced(mid("b")).unwrap();
        let third = receipts.announced(mid("a")).unwrap();
        assert_eq!(receipts.answered(&second), vec![mid("a"), mid("b")]);
        assert_eq!(receipts.answered(&second), vec![]);
        assert_eq!(receipts.answered(&third), vec![mid("a")]);
    }

    #[test]
    fn a_pong_without_ping_reads_nothing() {
        let mut receipts = TrackReceipts::default();
        receipts.announced(mid("a")).unwrap();
        for payload in [&b""[..], b"hello", &0u64.to_be_bytes(), &2u64.to_be_bytes()] {
            assert_eq!(receipts.answered(payload), vec![], "{payload:?}");
        }
    }

    #[test]
    fn a_client_that_never_answers_is_bounded() {
        let mut receipts = TrackReceipts::default();
        for _ in 0..MAX_UNREAD {
            receipts.announced(mid("a")).unwrap();
        }
        assert_eq!(receipts.announced(mid("a")), Err(Unanswered));
    }
}
