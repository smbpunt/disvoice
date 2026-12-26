//! Frames far larger than the read buffer of the WebSocket, 8 KiB on both
//! sides, against a real server: they are read whole, in several times.

mod common;
mod policy_common;
mod raw_common;
mod support;

use common::{Client, config, start_server};
use disvoice_protocol::{
    ClientFrame, ClientMessage, HistoryAnchor, MAX_FRAME_BYTES, MAX_MESSAGE_CHARS, MessageBody,
    OutgoingContent, RequestId, ServerMessage,
};
use policy_common::channel_named;
use raw_common::{Raw, Received};
use support::wait_for;
use tokio_tungstenite::tungstenite::Message;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// Message as long as allowed, each character on four bytes, different at
/// each end.
fn long_body(index: usize) -> String {
    let start = format!("{index}<");
    let end = format!(">{index}");
    let filling = MAX_MESSAGE_CHARS - start.len() - end.len();
    format!("{start}{}{end}", "🦀".repeat(filling))
}

/// `frame` written with every character beyond ASCII escaped: the same
/// message, three times longer.
fn escaped(frame: &ClientFrame) -> String {
    let mut text = String::new();
    for character in serde_json::to_string(frame).unwrap().chars() {
        if character.is_ascii() {
            text.push(character);
            continue;
        }
        for unit in character.encode_utf16(&mut [0; 2]) {
            text.push_str(&format!("\\u{unit:04x}"));
        }
    }
    text
}

/// Five messages of 24 KB each reach the server, then come back to the
/// application in a single page of 40 KB.
#[tokio::test]
async fn large_frames_are_read_whole_on_both_sides() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut alice = Client::new()
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let channel_id = channel_named(&alice, "général");
    let mut bob = Raw::open(server.local_addr()).await;
    bob.log_in(&Client::new().identity, "bob").await;
    for index in 0..5 {
        let body = MessageBody::new(long_body(index)).unwrap();
        let request_id = RequestId(10 + u32::try_from(index).unwrap());
        let text = escaped(&ClientFrame {
            request_id,
            message: ClientMessage::SendMessage {
                channel_id,
                content: OutgoingContent::text(body),
                reply_to: None,
            },
        });
        assert!((20_000..MAX_FRAME_BYTES).contains(&text.len()));
        bob.send_raw(Message::text(text)).await;
        let acknowledged = ServerMessage::Ack { request_id };
        loop {
            match bob.receive().await {
                Received::Message(message) if *message == acknowledged => break,
                Received::Message(message) => {
                    assert!(!matches!(*message, ServerMessage::Error { .. }));
                }
                Received::Closed => panic!("connection closed"),
            }
        }
    }
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    alice.send(request).await.unwrap();
    let is_page = |message: &ServerMessage| matches!(message, ServerMessage::History { .. });
    let page = wait_for(&mut alice, is_page).await;
    assert!(serde_json::to_string(&page).unwrap().len() > 40_000);
    let ServerMessage::History { messages, .. } = page else {
        unreachable!()
    };
    let read: Vec<&str> = messages
        .iter()
        .map(|m| m.content.as_text().unwrap().body_text())
        .collect();
    let sent: Vec<String> = (0..5).rev().map(long_body).collect();
    assert_eq!(read, sent);
    server.shutdown().await;
}
