//! The heaviest real message (T104, F281) on a real server: 2 000
//! characters of four bytes, spans towards a nickname of 32 characters of
//! four bytes, author with such a nickname, 5 images with names of 255
//! characters of four bytes, quote of a message of the same kind, 5
//! reactions with the longest emojis. Every frame that carries it
//! (`message_created`, `message_edited`, `history`, `pins`,
//! `search_results`) fits in `MAX_FRAME_BYTES`.

mod common;
mod files_common;
mod profile_common;
mod raw_common;
mod support;

use std::net::SocketAddr;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{
    ChannelId, ClientMessage, Emoji, FileIds, FileName, FileSize, HistoryAnchor, ImageFormat,
    MAX_FILE_NAME_CHARS, MAX_FRAME_BYTES, MAX_MESSAGE_CHARS, MAX_NICKNAME_CHARS, MessageBody,
    MessageId, OutgoingContent, PixelSize, SearchQuery, SearchScope, ServerMessage, ThumbnailSize,
    UploadContent, UploadId, UploadIds, UploadSpec,
};
use files_common::{Session, put};
use profile_common::{GENERAL, is_renamed, rename_self};

/// Nickname of 32 characters of four bytes.
fn long_nickname(character: char) -> String {
    character.to_string().repeat(MAX_NICKNAME_CHARS)
}

/// `MAX_MESSAGE_CHARS` characters: a searchable word, `count` times
/// `@nickname`, then characters of four bytes.
fn text(nickname: &str, count: usize) -> String {
    let head = format!("motclé {}", format!("@{nickname} ").repeat(count));
    let tail = "🌍".repeat(MAX_MESSAGE_CHARS - head.chars().count());
    format!("{head}{tail}")
}

/// Uploads an image of the largest declared size, named with 255
/// characters of four bytes.
async fn heavy_image(session: &mut Session, server: SocketAddr, channel: ChannelId) -> UploadId {
    let side = PixelSize::new(disvoice_protocol::MAX_PIXEL_SIZE).unwrap();
    let spec = UploadSpec {
        name: FileName::new("📁".repeat(MAX_FILE_NAME_CHARS)).unwrap(),
        size: FileSize::new(6).unwrap(),
        content: UploadContent::Image {
            format: ImageFormat::Jpeg,
            width: side,
            height: side,
            thumbnail_size: ThumbnailSize::new(3).unwrap(),
        },
    };
    let upload = session.begin(channel, spec).await.unwrap();
    for (part, bytes) in [("", b"pixels".as_slice()), ("/thumbnail", b"min")] {
        let path = format!("/uploads/{upload}{part}");
        assert_eq!(
            put(server, Some(&session.token), &path, bytes).await.status,
            204
        );
    }
    upload
}

/// Sends `body` with 5 heavy images, quoting `reply_to`; the size of the
/// `message_created` frame and the message.
async fn post(
    session: &mut Session,
    server: SocketAddr,
    body: &str,
    reply_to: Option<MessageId>,
) -> (usize, MessageId) {
    let channel_id = session.server.channels[0].id;
    let mut uploads = Vec::new();
    for _ in 0..5 {
        uploads.push(heavy_image(session, server, channel_id).await);
    }
    let body = MessageBody::new(body).unwrap();
    let content = OutgoingContent::new(Some(body), UploadIds::new(uploads).unwrap()).unwrap();
    let request = ClientMessage::SendMessage {
        channel_id,
        content,
        reply_to,
    };
    session.ask(request).await.0.unwrap();
    let frame = session
        .wait_for(|m| matches!(m, ServerMessage::MessageCreated { .. }))
        .await;
    let ServerMessage::MessageCreated { message } = &frame else {
        unreachable!()
    };
    (bytes(&frame), message.id)
}

fn bytes(frame: &ServerMessage) -> usize {
    serde_json::to_vec(frame).unwrap().len()
}

/// Five different emojis of 35 bytes, the longest accepted.
fn longest_emojis() -> Vec<Emoji> {
    [
        "\u{1F3FB}",
        "\u{1F3FC}",
        "\u{1F3FD}",
        "\u{1F3FE}",
        "\u{1F3FF}",
    ]
    .iter()
    .map(|tone| {
        let kiss = format!(
            "\u{1F469}{tone}\u{200D}\u{2764}\u{FE0F}\u{200D}\u{1F48B}\u{200D}\u{1F468}{tone}"
        );
        assert_eq!(kiss.len(), 35);
        Emoji::new(&kiss).unwrap()
    })
    .collect()
}

/// Five reactions and the pin of `message`.
async fn react_and_pin(session: &mut Session, message_id: MessageId) {
    for emoji in longest_emojis() {
        let request = ClientMessage::AddReaction { message_id, emoji };
        session.ask(request).await.0.unwrap();
    }
    session
        .ask(ClientMessage::PinMessage { message_id })
        .await
        .0
        .unwrap();
}

/// Size of the first frame accepted by `is_page` that answers `request`.
async fn page_bytes<F>(session: &mut Session, request: ClientMessage, is_page: F) -> usize
where
    F: Fn(&ServerMessage) -> bool,
{
    let (answer, before) = session.ask(request).await;
    answer.unwrap();
    let frame = match before.into_iter().find(&is_page) {
        Some(frame) => frame,
        None => session.wait_for(&is_page).await,
    };
    bytes(&frame)
}

/// Sizes of the reading frames, in this order: `history`, `pins` and
/// `search_results`, each at the most recent message then before it.
async fn reading_frames(session: &mut Session, newest: MessageId) -> Vec<(&'static str, usize)> {
    let channel_id = session.server.channels[0].id;
    let mut sizes = Vec::new();
    for (label, before) in [("latest", None), ("before", Some(newest))] {
        let anchor = before.map_or(HistoryAnchor::Latest, |id| HistoryAnchor::Before {
            message_id: id,
        });
        let request = ClientMessage::FetchHistory { channel_id, anchor };
        let size = page_bytes(session, request, |m| {
            matches!(m, ServerMessage::History { .. })
        })
        .await;
        sizes.push((label, size));
        let request = ClientMessage::FetchPins { channel_id, before };
        let size = page_bytes(session, request, |m| {
            matches!(m, ServerMessage::Pins { .. })
        })
        .await;
        sizes.push((label, size));
        let request = ClientMessage::SearchMessages {
            scope: SearchScope::Server,
            query: SearchQuery::new("motclé").unwrap(),
            before,
        };
        let is_results = |m: &ServerMessage| matches!(m, ServerMessage::SearchResults { .. });
        sizes.push((label, page_bytes(session, request, is_results).await));
    }
    sizes
}

#[tokio::test]
async fn the_heaviest_message_fits_in_every_frame() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut target = Session::open(address, &Client::new(), "😀😁").await;
    let mut alice = Session::open(address, &admin, &long_nickname('🦀')).await;
    // Written under a short nickname, shown under the long one: 100 spans.
    let short = text("😀😁", 100);
    let (_, quoted) = post(&mut alice, address, &short, None).await;
    let (_, older) = post(&mut alice, address, &short, Some(quoted)).await;
    let long = long_nickname('🐙');
    assert_eq!(rename_self(&mut target, &long).await.0, Ok(()));
    alice
        .wait_for(|m| is_renamed(m, target.user_id, &long))
        .await;
    // Written under the long nickname: as many spans as the text holds.
    let written = text(&long, 58);
    let (created, newest) = post(&mut alice, address, &written, Some(quoted)).await;
    let edit = ClientMessage::EditMessage {
        message_id: newest,
        body: Some(MessageBody::new(written.as_str()).unwrap()),
        remove_attachments: FileIds::new(Vec::new()).unwrap(),
    };
    alice.ask(edit).await.0.unwrap();
    let edited = alice
        .wait_for(|m| matches!(m, ServerMessage::MessageEdited { .. }))
        .await;
    react_and_pin(&mut alice, older).await;
    react_and_pin(&mut alice, newest).await;

    let mut sizes = vec![
        ("message_created", created),
        ("message_edited", bytes(&edited)),
    ];
    sizes.extend(reading_frames(&mut alice, newest).await);
    eprintln!("frame sizes: {sizes:?}");
    for (label, size) in sizes {
        assert!(size <= MAX_FRAME_BYTES, "{label}: {size} bytes");
    }
    server.shutdown().await;
}
