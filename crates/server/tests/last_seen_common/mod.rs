//! Tools for the tests of the last seen dates (F586): a server whose clock is
//! manual, an admin who watches, and the dates read in its database.

#![allow(dead_code)]

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{Status, UserId};
use disvoice_server::{Clock, Config, ManualClock, RunningServer};
use rusqlite::OpenFlags;
use tempfile::TempDir;

use crate::common::{Client, config_with_admin};
use crate::files_common::Session;
use crate::profile_common::{WITH_VOICE, disconnected, fetch_profile};
use crate::storage_common::{START, start_server};

/// A server, its folder, its clock and an admin who watches.
pub struct World {
    pub server: RunningServer,
    pub data: TempDir,
    pub clock: Arc<ManualClock>,
    pub admin: Session,
    pub admin_client: Client,
}

/// Date noted for a member, read in the file.
pub fn date_in(data: &Path, user: UserId) -> Option<i64> {
    let path = data.join("disvoice.sqlite");
    let read = rusqlite::Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY);
    let id = i64::try_from(user.get()).unwrap();
    let query = "SELECT last_seen_at FROM users WHERE id = ?1";
    let date = read.unwrap().query_row(query, [id], |row| row.get(0));
    date.unwrap()
}

/// `seconds` after the start of the clock.
pub fn at(seconds: i64) -> Option<i64> {
    Some(START.0 + seconds * 1_000)
}

/// Own status of `session`, answered by the registry: what it was told before
/// is dated.
pub async fn fetch_status(session: &mut Session) -> Option<Status> {
    let user_id = session.user_id;
    fetch_profile(session, user_id).await.unwrap().status
}

impl World {
    pub async fn open() -> Self {
        let admin_client = Client::new();
        let config = config_with_admin(&admin_client, WITH_VOICE);
        Self::open_with(config, admin_client, tempfile::tempdir().unwrap()).await
    }

    pub async fn open_with(config: Config, admin_client: Client, data: TempDir) -> Self {
        let (server, clock) = start_server(config, data.path()).await;
        let admin = Session::open(server.local_addr(), &admin_client, "admin").await;
        Self {
            server,
            data,
            clock,
            admin,
            admin_client,
        }
    }

    pub async fn enter(&self, client: &Client, nickname: &str, status: Status) -> Session {
        Session::open_as(self.server.local_addr(), client, nickname, status).await
    }

    /// Waits for this date to be written.
    pub async fn dated(&self, user: UserId, expected: Option<i64>) {
        for _ in 0..200 {
            if date_in(self.data.path(), user) == expected {
                return;
            }
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
        let found = date_in(self.data.path(), user);
        panic!("{expected:?} expected for {user}, got {found:?}");
    }

    /// Closes `session`, seen by the others, and waits for its departure.
    pub async fn close(&mut self, session: Session) {
        let gone = disconnected(session.user_id);
        drop(session);
        self.admin.wait_for(|m| *m == gone).await;
    }

    /// Closes `session`, invisible, and leaves the server the time to see it:
    /// by design, nothing tells it to anyone.
    pub async fn close_hidden(&self, session: Session) {
        drop(session);
        tokio::time::sleep(Duration::from_millis(300)).await;
    }

    pub fn now(&self) -> i64 {
        self.clock.now().0
    }

    /// Stops the server; its folder.
    pub async fn stop(self) -> TempDir {
        self.server.shutdown().await;
        self.data
    }
}
