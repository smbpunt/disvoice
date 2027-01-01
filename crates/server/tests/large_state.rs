//! A server whose state is heavier than an ordinary frame (D83): a real
//! client connects to it, then is given the whole state again.

mod common;
mod files_common;
mod raw_common;
mod support;

use std::fmt::Write;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::{Role, ServerState};
use disvoice_protocol::{MAX_FRAME_BYTES, MAX_STATE_FRAME_BYTES, ServerMessage, Status};
use files_common::Session;
use support::wait_for;

/// Most characters of the name of a channel.
const MAX_CHANNEL_NAME_CHARS: usize = 64;

/// Channels with the longest names, in four bytes a character, the last one
/// for the admins alone.
fn channels(count: usize) -> String {
    let mut text = String::new();
    for index in 0..count {
        let number = format!("{index:03}");
        let name = "😀".repeat(MAX_CHANNEL_NAME_CHARS - number.len()) + &number;
        let block = "[[channels]]\ntype = \"voice\"\nname = ";
        writeln!(text, "{block}\"{name}\"").unwrap();
    }
    text + "view = []\n"
}

/// The state weighs more than 64 KiB: the client connects, and accepts it
/// again in `view_refreshed` once it is an admin.
#[tokio::test]
async fn a_client_receives_a_state_above_an_ordinary_frame() {
    const CHANNELS: usize = 200;
    let (admin, client) = (Client::new(), Client::new());
    let data = tempfile::tempdir().unwrap();
    let config = config_with_admin(&admin, &channels(CHANNELS));
    let server = start_server(config, data.path()).await;
    let address = server.local_addr();
    let online = Status::Online;
    let (_, welcome) = Session::open_framed(address, &Client::new(), "brut", online).await;
    let weight = welcome.len();
    assert!(weight > MAX_FRAME_BYTES, "{weight} bytes");
    assert!(weight <= MAX_STATE_FRAME_BYTES, "{weight} bytes");

    let mut alice = client.connect(address, "alice", None).await.unwrap();
    let mut state = ServerState::from_welcome(alice.welcome());
    assert_eq!(state.channels().len(), CHANNELS - 1);
    let mut chief = admin.connect(address, "chef", None).await.unwrap();
    let user_id = alice.welcome().user_id;
    chief.set_role(user_id, Role::Admin).await.unwrap();
    let refreshed =
        |message: &ServerMessage| matches!(message, ServerMessage::ViewRefreshed { .. });
    let message = wait_for(&mut alice, refreshed).await;
    let weight = serde_json::to_string(&message).unwrap().len();
    assert!(weight > MAX_FRAME_BYTES, "{weight} bytes");
    state.apply(&message);
    assert_eq!(state.channels().len(), CHANNELS);
    server.shutdown().await;
}
