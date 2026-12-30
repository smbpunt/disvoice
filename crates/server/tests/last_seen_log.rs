//! What the logs say of the connections (F586): those of a shown member, and
//! nothing of an invisible one, at any level. The logs of this binary are
//! captured whole; the lines of the server are checked.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod storage_common;
mod support;

use std::io::Write;
use std::sync::{Arc, Mutex, PoisonError};

use common::{Client, config_with_admin};
use disvoice_protocol::{Status, UserId};
use files_common::Session;
use profile_common::{WITH_VOICE, disconnected, set_status};
use storage_common::start_server;

#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl Write for Capture {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let mut bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Capture {
    /// What the server logged of this member, in order, without the date nor
    /// the module.
    fn lines_about(&self, nickname: &str, user: UserId) -> Vec<String> {
        let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let logs = String::from_utf8_lossy(&bytes).into_owned();
        let words = |text: &str| -> Vec<String> {
            let split = text.split(|c: char| !c.is_alphanumeric());
            split.map(str::to_owned).collect()
        };
        let id = user.get().to_string();
        logs.lines()
            .filter_map(|line| line.split_once("disvoice_server"))
            .filter_map(|(_, line)| line.split_once(": "))
            .map(|(_, message)| message.to_owned())
            .filter(|message| {
                let words = words(message);
                let named = words.windows(2).any(|w| w[0] == "user" && w[1] == id);
                named || words.iter().any(|word| word == nickname)
            })
            .collect()
    }
}

#[tokio::test]
async fn the_logs_say_nothing_of_an_invisible_session() {
    let capture = Capture::default();
    let writer = capture.clone();
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(move || writer.clone())
        .init();
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let config = config_with_admin(&admin_client, WITH_VOICE);
    let (server, _clock) = start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;

    let mut ghost = Session::open_as(address, &Client::new(), "ghost", Status::Invisible).await;
    let ghost_id = ghost.user_id;
    // Enough requests for the session to be slowed down.
    for _ in 0..60 {
        set_status(&mut ghost, Status::Invisible).await.0.unwrap();
    }
    drop(ghost);

    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let bob_id = bob.user_id;
    for status in [Status::Away, Status::Invisible, Status::Online] {
        set_status(&mut bob, status).await.0.unwrap();
    }
    drop(bob);
    admin.wait_for(|m| *m == disconnected(bob_id)).await;
    admin.wait_for(|m| *m == disconnected(bob_id)).await;
    let mut carol = Session::open(address, &Client::new(), "carol").await;
    let carol_id = carol.user_id;
    set_status(&mut carol, Status::Invisible).await.0.unwrap();
    drop(carol);
    server.shutdown().await;

    let (came, left) = (
        |name: &str, id| format!("{name} connected (user {id})"),
        |name: &str, id| format!("{name} disconnected (user {id})"),
    );
    assert_eq!(capture.lines_about("ghost", ghost_id), Vec::<String>::new());
    let bob_lines = [
        came("bob", bob_id),
        left("bob", bob_id),
        came("bob", bob_id),
        left("bob", bob_id),
    ];
    assert_eq!(capture.lines_about("bob", bob_id), bob_lines);
    // Turned invisible, then gone: only the first is said.
    let carol_lines = [came("carol", carol_id), left("carol", carol_id)];
    assert_eq!(capture.lines_about("carol", carol_id), carol_lines);
    let bytes = capture.0.lock().unwrap_or_else(PoisonError::into_inner);
    let slowed = String::from_utf8_lossy(&bytes).contains("session slowed down by");
    assert!(slowed, "the capture sees the slowing down");
}
