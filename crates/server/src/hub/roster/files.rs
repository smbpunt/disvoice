//! File token of each online session (F231): drawn at the handshake, it lets
//! the HTTP requests find their session. It dies with the session entry: the
//! `watch` it holds closes, which cuts the transfers in progress.

use std::sync::Arc;

use disvoice_protocol::{FileToken, UserId};
use tokio::sync::{Semaphore, watch};

use super::Roster;
use crate::rights::{Company, SessionKey, Viewer};

/// Transfers at the same time for one session (T76).
pub(crate) const TRANSFERS_PER_SESSION: usize = 4;

/// File access of a session, kept in its entry.
#[derive(Debug)]
pub(super) struct FileAccess {
    token: FileToken,
    /// Dropped with the entry: the receivers see the session closed.
    closed: watch::Sender<()>,
    slots: Arc<Semaphore>,
}

/// Session found by its file token, for one HTTP request.
#[derive(Debug, Clone)]
pub(crate) struct FileSession {
    /// Session, owner of its uploads.
    pub(crate) key: SessionKey,
    /// What it sees now.
    pub(crate) viewer: Viewer,
    /// Whom it sees in voice now.
    pub(crate) company: Company,
    /// Changes to closed when the session leaves.
    pub(crate) closed: watch::Receiver<()>,
    /// Transfers allowed at the same time.
    pub(crate) slots: Arc<Semaphore>,
}

/// Compares two tokens in a time that does not depend on their content.
fn same_token(a: &FileToken, b: &FileToken) -> bool {
    let difference = a
        .as_bytes()
        .iter()
        .zip(b.as_bytes())
        .fold(0_u8, |acc, (x, y)| acc | (x ^ y));
    difference == 0
}

impl Roster {
    /// Gives session `serial` of `user_id` its file token; `false` if it
    /// is no longer online.
    pub(crate) fn open_files(&mut self, user_id: UserId, serial: u64, token: FileToken) -> bool {
        let Some(entry) = self.entries.get_mut(user_id) else {
            return false;
        };
        if entry.serial != serial {
            return false;
        }
        let (closed, _) = watch::channel(());
        entry.files = Some(FileAccess {
            token,
            closed,
            slots: Arc::new(Semaphore::new(TRANSFERS_PER_SESSION)),
        });
        true
    }

    /// Online session that holds `token`. Every entry is compared, each in
    /// constant time.
    pub(crate) fn file_session(&self, token: &FileToken) -> Option<FileSession> {
        let mut found = None;
        for (user_id, entry) in self.entries.iter() {
            let Some(files) = &entry.files else { continue };
            if same_token(&files.token, token) {
                found = Some(FileSession {
                    key: SessionKey {
                        user: *user_id,
                        serial: entry.serial,
                    },
                    viewer: entry.session.viewer(),
                    company: self.company_of(*user_id),
                    closed: files.closed.subscribe(),
                    slots: Arc::clone(&files.slots),
                });
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use crate::rights::fixtures::{Rank, standing_of};
    use disvoice_protocol::{Nickname, OnlineUser};
    use tokio::sync::mpsc;

    use super::*;
    use crate::config::MaxUsers;
    use crate::hub::OnlineSession;

    fn token(byte: u8) -> FileToken {
        FileToken::from_bytes([byte; 32])
    }

    fn join(
        roster: &mut Roster,
        id: u64,
    ) -> (
        UserId,
        u64,
        mpsc::Receiver<disvoice_protocol::ServerMessage>,
    ) {
        let user_id = UserId::new(id).unwrap();
        let user = OnlineUser {
            user_id,
            nickname: Nickname::new(format!("user{id}")).unwrap(),
            standing: standing_of(Rank::Member),
            status: disvoice_protocol::Status::Online,
            avatar: None,
        };
        let (outbox, receiver) = mpsc::channel(8);
        let session = OnlineSession::new(user);
        let joined = roster.join(session, outbox, MaxUsers::DEFAULT).unwrap();
        (user_id, joined.serial, receiver)
    }

    #[test]
    fn a_token_finds_its_session_until_it_leaves() {
        let mut roster = Roster::default();
        let (alice, serial, _queue) = join(&mut roster, 1);
        assert!(roster.file_session(&token(7)).is_none());
        assert!(roster.open_files(alice, serial, token(7)));
        let found = roster.file_session(&token(7)).unwrap();
        assert_eq!(
            found.key,
            SessionKey {
                user: alice,
                serial
            }
        );
        assert!(roster.file_session(&token(8)).is_none());
        assert!(roster.leave(alice, serial));
        assert!(roster.file_session(&token(7)).is_none());
        assert!(
            found.closed.has_changed().is_err(),
            "closed with the session"
        );
    }

    #[test]
    fn a_replaced_session_loses_its_token() {
        let mut roster = Roster::default();
        let (alice, first, _queue) = join(&mut roster, 1);
        assert!(roster.open_files(alice, first, token(1)));
        let (_, second, _queue) = join(&mut roster, 1);
        assert!(roster.file_session(&token(1)).is_none());
        assert!(!roster.open_files(alice, first, token(2)));
        assert!(roster.open_files(alice, second, token(3)));
    }

    #[test]
    fn tokens_are_compared_byte_by_byte() {
        let mut other = [7_u8; 32];
        other[31] = 8;
        assert!(same_token(&token(7), &token(7)));
        assert!(!same_token(&token(7), &FileToken::from_bytes(other)));
    }
}
