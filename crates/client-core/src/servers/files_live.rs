//! A manager against a real server, for the file requests.

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use disvoice_protocol::{
    ChannelId, FileName, FileSize, Nickname, UploadContent, UploadSpec, UploadTarget,
};
use disvoice_server::RunningServer;
use tempfile::TempDir;

use crate::address::ServerAddress;
use crate::connection::ConnectRequest;
use crate::identity::Identity;
use crate::known_servers::KnownServers;
use crate::servers::{ConnectionStatus, ManagerOptions, ServerEventKind, ServerManager};

pub(super) const WAIT: Duration = Duration::from_secs(30);

/// A manager with its own data folder.
pub(super) fn member() -> (ServerManager, TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (identity, _) = Identity::load_or_create(dir.path()).unwrap();
    let known = KnownServers::load(dir.path()).unwrap();
    let (manager, _voice) =
        ServerManager::new(Arc::new(identity), known, ManagerOptions::default());
    (manager, dir)
}

/// Adds `server` and waits for its session; the first channel.
pub(super) async fn connect(manager: &mut ServerManager, server: &RunningServer) -> ChannelId {
    let request = ConnectRequest {
        address: ServerAddress::new("127.0.0.1", server.local_addr().port()).unwrap(),
        nickname: Nickname::new("alice").unwrap(),
        password: None,
    };
    let id = manager.add_server(request).unwrap();
    let connected = async {
        loop {
            let event = manager.next_event().await.unwrap();
            if matches!(
                event.kind,
                ServerEventKind::Status(ConnectionStatus::Connected)
            ) {
                return;
            }
        }
    };
    tokio::time::timeout(WAIT, connected).await.unwrap();
    manager.state(id).unwrap().channels()[0].id
}

pub(super) fn target(channel_id: ChannelId) -> UploadTarget {
    UploadTarget::Channel { channel_id }
}

pub(super) fn spec() -> UploadSpec {
    UploadSpec {
        name: FileName::new("a.txt").unwrap(),
        size: FileSize::new(10).unwrap(),
        content: UploadContent::File,
    }
}

/// `step`, the manager's events read meanwhile.
pub(super) async fn drive<T>(manager: &mut ServerManager, step: impl Future<Output = T>) -> T {
    tokio::pin!(step);
    let driving = async {
        loop {
            tokio::select! {
                out = &mut step => return out,
                _ = manager.next_event() => {}
            }
        }
    };
    tokio::time::timeout(WAIT, driving).await.unwrap()
}
