//! What the server logs of a direct message (F330): neither its text nor
//! the name of its files, nor the name or the participants of a group, at
//! any level, whatever the request, refused ones included. The logs of
//! this binary are captured whole; the lines of the server's crates are
//! checked (the WebSocket library dumps the frames at the `trace` level,
//! which the server leaves off by default: `info`).

mod common;
mod direct_common;
mod files_common;
mod raw_common;

use std::io::Write;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use common::{Client, config_with_admin, start_server};
use direct_common::{add, create_group, direct_with, hide, leave, list, remove, rename, typing};
use disvoice_protocol::{ClientMessage, Emoji, SearchQuery, SearchScope};
use files_common::Session;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";
const TEXT: &str = "chuchotement-unique-42";
const EDITED: &str = "murmure-modifie-42";
const FILE: &str = "fichier-intime-42.bin";
const GROUP: &str = "groupe-discret-42";
const RENAMED: &str = "groupe-renomme-42";
const PARTICIPANT: &str = "participante-cachee-42";

fn log_buffer() -> Arc<Mutex<Vec<u8>>> {
    static BUFFER: OnceLock<Arc<Mutex<Vec<u8>>>> = OnceLock::new();
    BUFFER
        .get_or_init(|| {
            let buffer = Arc::new(Mutex::new(Vec::new()));
            let writer = Arc::clone(&buffer);
            let _ = tracing_subscriber::fmt()
                .with_ansi(false)
                .with_max_level(tracing::Level::TRACE)
                .with_writer(move || Capture(Arc::clone(&writer)))
                .try_init();
            buffer
        })
        .clone()
}

struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// F330: a whole conversation, and the life of a group, leave no text, no
/// file name, no group name and no participant in the logs.
#[tokio::test]
async fn the_logs_hold_neither_text_nor_file_name() {
    let buffer = log_buffer();
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let mut root = Session::open(address, &admin, "root").await;
    let place = direct_with(&mut alice, bob.user_id).await;
    let upload = alice.upload(address, place, FILE, b"contenu").await;
    let message = alice.send(place, Some(TEXT), &[upload]).await.unwrap();
    alice.edit(message.id, Some(EDITED), &[]).await.unwrap();
    let emoji = Emoji::new("👍").unwrap();
    let react = ClientMessage::AddReaction {
        message_id: message.id,
        emoji,
    };
    bob.ask(react).await.0.unwrap();
    let search = ClientMessage::SearchMessages {
        scope: SearchScope::Channel { channel_id: place },
        query: SearchQuery::new(EDITED).unwrap(),
        before: None,
    };
    bob.ask(search.clone()).await.0.unwrap();
    // Refused: the admin takes no part.
    assert!(root.ask(search).await.0.is_err());
    assert!(root.send(place, Some(TEXT), &[]).await.is_err());
    hide(&mut bob, place).await.unwrap();
    list(&mut alice).await;
    group_life(&mut alice, &mut bob, address).await;
    let logs = {
        let bytes = buffer.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let ours: Vec<&str> = logs
        .lines()
        .filter(|line| {
            let target = line.split_whitespace().nth(2).unwrap_or_default();
            target.starts_with("disvoice")
        })
        // A member's own connection names them: no conversation in it.
        .filter(|line| !line.contains("connected (user "))
        .collect();
    assert!(!ours.is_empty(), "the capture works");
    for secret in [TEXT, EDITED, FILE, GROUP, RENAMED, PARTICIPANT] {
        let found: Vec<&&str> = ours.iter().filter(|line| line.contains(secret)).collect();
        assert!(found.is_empty(), "{secret} in the logs: {found:?}");
    }
    server.shutdown().await;
}

/// A group named, renamed, grown, shrunk, written in and left, refusals
/// included.
async fn group_life(alice: &mut Session, bob: &mut Session, address: std::net::SocketAddr) {
    let carol = Session::open(address, &Client::new(), PARTICIPANT).await;
    let dave = Session::open(address, &Client::new(), "dave").await;
    let invitees = [bob.user_id, carol.user_id];
    let group = create_group(alice, &invitees, Some(GROUP)).await.unwrap();
    let place = group.parts().channel_id;
    alice.send(place, Some(TEXT), &[]).await.unwrap();
    rename(alice, place, Some(RENAMED)).await.unwrap();
    assert!(rename(bob, place, Some(GROUP)).await.is_err());
    add(alice, place, dave.user_id).await.unwrap();
    typing(bob, place).await.unwrap();
    remove(alice, place, carol.user_id).await.unwrap();
    assert!(remove(alice, place, carol.user_id).await.is_err());
    for member in [alice, bob] {
        leave(member, place).await.unwrap();
    }
}
