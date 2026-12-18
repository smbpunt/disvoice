//! Tests: someone connected directly to a server, who watches what the
//! server tells about the presence of another member (F284 to F287).

use std::time::Duration;

use disvoice_protocol::{Nickname, ProfileEvent, ServerMessage, Status, UserId};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use crate::address::ServerAddress;
use crate::connection::{ConnectRequest, Connection, connect};
use crate::identity::Identity;
use crate::known_servers::KnownServers;

const WAIT: Duration = Duration::from_secs(30);

/// What the observer learns about the watched member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    /// `user_connected`, with this status.
    Connected(Status),
    /// `status_changed` to this status.
    Changed(Status),
    /// `user_disconnected`.
    Disconnected,
}

/// Connected observer, watching the member called `name`.
pub(crate) struct Observer {
    connection: Connection,
    name: String,
    /// Identifier of the watched member, once seen.
    watched: Option<UserId>,
    _dir: TempDir,
}

impl Observer {
    /// Connects to `server` and watches `name`.
    pub(crate) async fn connect(server: &RunningServer, name: &str) -> Self {
        let dir = tempfile::tempdir().expect("temporary folder");
        let (identity, _) = Identity::load_or_create(dir.path()).expect("identity");
        let mut known = KnownServers::load(dir.path()).expect("known servers");
        let request = ConnectRequest {
            address: ServerAddress::new("127.0.0.1", server.local_addr().port()).expect("address"),
            nickname: Nickname::new("observer").expect("nickname"),
            password: None,
        };
        let connection = connect(&request, &identity, &mut known)
            .await
            .expect("connection");
        let users = &connection.welcome().server.users;
        let watched = users.iter().find(|user| user.nickname.as_str() == name);
        let watched = watched.map(|user| user.user_id);
        Self {
            connection,
            name: name.to_owned(),
            watched,
            _dir: dir,
        }
    }

    /// Next thing told about the watched member; fails the test after a
    /// long wait.
    pub(crate) async fn next(&mut self) -> Seen {
        let reading = async {
            loop {
                let message = self.connection.next_message().await.expect("message");
                if let Some(seen) = self.about_watched(message) {
                    return seen;
                }
            }
        };
        match tokio::time::timeout(WAIT, reading).await {
            Ok(seen) => seen,
            Err(_) => panic!("nothing told about {}", self.name),
        }
    }

    /// What `message` tells about the watched member, if anything.
    fn about_watched(&mut self, message: ServerMessage) -> Option<Seen> {
        if let ServerMessage::UserConnected { user } = &message
            && user.nickname.as_str() == self.name
        {
            self.watched = Some(user.user_id);
            return Some(Seen::Connected(user.status));
        }
        if let ServerMessage::UserDisconnected { user_id } = &message
            && Some(*user_id) == self.watched
        {
            return Some(Seen::Disconnected);
        }
        if let ServerMessage::Profile(ProfileEvent::StatusChanged { user_id, status }) = message
            && Some(user_id) == self.watched
        {
            return Some(Seen::Changed(status));
        }
        None
    }
}
