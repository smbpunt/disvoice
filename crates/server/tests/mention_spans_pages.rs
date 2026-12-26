//! Mention spans counted in the size of the pages (T104, F281): pages of
//! messages with 100 spans fit in `MAX_PAGE_BYTES`; a message that exceeds
//! it alone (spans showing a long nickname, quote of the same kind) goes
//! alone in its page, and the frame fits in `MAX_FRAME_BYTES`, for
//! `history`, `pins` and `search_results`.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod support;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{
    ChatMessage, ClientMessage, HistoryAnchor, MAX_FRAME_BYTES, MAX_MENTION_SPANS,
    MAX_MESSAGE_CHARS, MAX_NICKNAME_CHARS, MAX_PAGE_BYTES, MessageId, Reply, SearchQuery,
    SearchScope, ServerMessage,
};
use files_common::Session;
use profile_common::{GENERAL, is_renamed, post_reply, rename_self};

/// A text of `MAX_MESSAGE_CHARS` characters: a searchable word, 100
/// `@xy`, then emojis of four bytes.
fn heavy_text() -> String {
    let head = format!("motclé {}", "@xy ".repeat(MAX_MENTION_SPANS));
    let tail = "😀".repeat(MAX_MESSAGE_CHARS - head.chars().count());
    format!("{head}{tail}")
}

/// Size of a frame and its messages.
fn measured(frame: ServerMessage) -> (usize, Vec<ChatMessage>) {
    let bytes = serde_json::to_vec(&frame).unwrap().len();
    let messages = match frame {
        ServerMessage::History { messages, .. }
        | ServerMessage::Pins { messages, .. }
        | ServerMessage::SearchResults { messages, .. } => messages,
        other => unreachable!("{other:?}"),
    };
    (bytes, messages)
}

/// Answer of `request`: the first frame accepted by `is_page`.
async fn page<F>(
    session: &mut Session,
    request: ClientMessage,
    is_page: F,
) -> (usize, Vec<ChatMessage>)
where
    F: Fn(&ServerMessage) -> bool,
{
    let (answer, before) = session.ask(request).await;
    answer.unwrap();
    let frame = match before.into_iter().find(&is_page) {
        Some(frame) => frame,
        None => session.wait_for(&is_page).await,
    };
    measured(frame)
}

async fn history(session: &mut Session) -> (usize, Vec<ChatMessage>) {
    let channel_id = session.server.channels[0].id;
    let anchor = HistoryAnchor::Latest;
    let request = ClientMessage::FetchHistory { channel_id, anchor };
    page(session, request, |m| {
        matches!(m, ServerMessage::History { .. })
    })
    .await
}

/// Every message of the page carries 100 spans showing `nickname`, its quote
/// included if any.
fn all_spans_show(messages: &[ChatMessage], nickname: &str) {
    for message in messages {
        let mut lists = vec![message.content.as_text().unwrap().mention_spans()];
        if let Some(Reply::Available { content, .. }) = &message.reply {
            lists.push(content.as_text().unwrap().mention_spans());
        }
        for list in lists {
            assert_eq!(list.as_slice().len(), MAX_MENTION_SPANS);
            assert!(
                list.as_slice()
                    .iter()
                    .all(|s| s.nickname.as_str() == nickname)
            );
        }
    }
}

/// A page made of the oversized message `id` alone, beyond `MAX_PAGE_BYTES`
/// and within `MAX_FRAME_BYTES`, its spans showing `nickname`.
fn alone((bytes, messages): (usize, Vec<ChatMessage>), id: MessageId, nickname: &str) {
    assert!(
        bytes > MAX_PAGE_BYTES && bytes <= MAX_FRAME_BYTES,
        "{bytes} bytes"
    );
    assert_eq!(messages.iter().map(|m| m.id).collect::<Vec<_>>(), [id]);
    all_spans_show(&messages, nickname);
}

#[tokio::test]
async fn pages_count_the_spans_and_an_oversized_message_goes_alone() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut target = Session::open(address, &Client::new(), "xy").await;
    let mut alice = Session::open(address, &admin, "alice").await;
    let general = alice.channel("général");
    let text = heavy_text();
    let first = alice.send(general, Some(&text), &[]).await.unwrap();
    let second = post_reply(&mut alice, &text, Some(first.id)).await;

    // Short nickname: both messages fit in one page.
    let (bytes, messages) = history(&mut alice).await;
    assert!(bytes <= MAX_PAGE_BYTES, "{bytes} bytes");
    assert_eq!(messages.len(), 2);
    all_spans_show(&messages, "xy");

    // The longest nickname in bytes: the reply exceeds a page alone.
    let long = "😀".repeat(MAX_NICKNAME_CHARS);
    assert_eq!(rename_self(&mut target, &long).await.0, Ok(()));
    alice
        .wait_for(|m| is_renamed(m, target.user_id, &long))
        .await;
    let page_of_history = history(&mut alice).await;
    alone(page_of_history, second.id, &long);

    let pin = ClientMessage::PinMessage {
        message_id: second.id,
    };
    alice.ask(pin).await.0.unwrap();
    let fetch = ClientMessage::FetchPins {
        channel_id: general,
        before: None,
    };
    let is_pins = |m: &ServerMessage| matches!(m, ServerMessage::Pins { .. });
    alone(page(&mut alice, fetch, is_pins).await, second.id, &long);

    let search = ClientMessage::SearchMessages {
        scope: SearchScope::Server,
        query: SearchQuery::new("motclé").unwrap(),
        before: None,
    };
    let is_results = |m: &ServerMessage| matches!(m, ServerMessage::SearchResults { .. });
    alone(page(&mut alice, search, is_results).await, second.id, &long);
    server.shutdown().await;
}
