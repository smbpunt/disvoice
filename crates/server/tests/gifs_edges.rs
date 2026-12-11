//! Edges of the GIF library, against a real server (F249, F250, F254): a
//! thumbnail with the same bytes as its GIF, a forged cursor, the shape of
//! a `GifId`, what does not count as a send, and the order of `ack` and
//! `gifs` on the wire.

mod common;
mod files_common;
mod gifs_common;
mod raw_common;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, FetchGifs, FileRequest, GifCursor, ImageFormat, ServerMessage,
    UploadTarget,
};
use files_common::{Session, put};
use gifs_common::{
    begin, fetch_page, gif_bytes, gif_named, gif_spec, import, library, names, post_gif, send_gif,
    upload_image,
};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\n\
[[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\n";

/// A GIF whose thumbnail has the same bytes as the GIF enters, then goes
/// out by `send_gif`.
#[tokio::test]
async fn a_gif_that_is_its_own_thumbnail_can_be_sent() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let bytes = gif_bytes("min");
    let mut spec = gif_spec("même.gif", bytes.len() as u64, ImageFormat::Gif);
    if let disvoice_protocol::UploadContent::Image { thumbnail_size, .. } = &mut spec.content {
        *thumbnail_size = disvoice_protocol::ThumbnailSize::new(bytes.len() as u64).unwrap();
    }
    let target = UploadTarget::Channel {
        channel_id: general,
    };
    let upload = begin(&mut alice, target, spec).await.unwrap();
    for part in ["", "/thumbnail"] {
        let path = format!("/uploads/{upload}{part}");
        assert_eq!(
            put(address, Some(&alice.token), &path, &bytes).await.status,
            204
        );
    }
    alice.send(general, None, &[upload]).await.unwrap();
    let gif = gif_named(&mut alice, "même").await;
    let sent = send_gif(&mut alice, general, gif, None).await;
    assert!(sent.is_ok(), "{sent:?}");
    server.shutdown().await;
}

/// F250: a cursor whose count is beyond what the database holds is a
/// malformed request, not a storage failure.
#[tokio::test]
async fn a_forged_cursor_is_malformed() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let forged = GifCursor::new("p_18446744073709551615_ab").unwrap();
    let page = fetch_page(&mut alice, None, Some(forged)).await.map(|_| ());
    assert_eq!(page, Err(ErrorCode::MalformedMessage));
    let most = GifCursor::new(format!("p_{}_ab", i64::MAX)).unwrap();
    assert!(fetch_page(&mut alice, None, Some(most)).await.is_ok());
    server.shutdown().await;
}

/// F254: a `GifId` is 32 hexadecimal characters drawn at random: neither the
/// `FileId` of the message it came from, nor a rank.
#[tokio::test]
async fn a_gif_id_reveals_nothing() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let first = post_gif(&mut alice, address, general, "un.gif", &gif_bytes("1")).await;
    post_gif(&mut alice, address, general, "deux.gif", &gif_bytes("2")).await;
    let ids = [
        gif_named(&mut alice, "un").await,
        gif_named(&mut alice, "deux").await,
    ];
    let file = first.content.attachments()[0].id.to_string();
    for id in &ids {
        let text = id.as_str();
        assert_eq!(text.len(), 32, "{text}");
        assert!(
            text.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        );
        assert_ne!(text, file);
    }
    let [one, two] = ids.map(|id| u128::from_str_radix(id.as_str(), 16).unwrap());
    assert!(one.abs_diff(two) > 1, "not consecutive");
    server.shutdown().await;
}

/// F249, F250: what an admin sends in a reserved channel, by `send_gif` or
/// as a file, does not count; a GIF sent three times in one message counts
/// once.
#[tokio::test]
async fn only_open_sends_count_once_per_message() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let (general, secret) = (alice.channel("général"), admin.channel("secret"));
    let (chat, chien) = (gif_bytes("chat"), gif_bytes("chien"));
    assert_eq!(import(&mut admin, address, "chat", &chat).await, Ok(()));
    assert_eq!(import(&mut admin, address, "chien", &chien).await, Ok(()));
    let chat_id = gif_named(&mut admin, "chat").await;
    for _ in 0..2 {
        send_gif(&mut admin, secret, chat_id.clone(), None)
            .await
            .unwrap();
        post_gif(&mut admin, address, secret, "chat.gif", &chat).await;
    }
    let chien_id = gif_named(&mut alice, "chien").await;
    send_gif(&mut alice, general, chien_id.clone(), None)
        .await
        .unwrap();
    assert_eq!(names(&mut alice).await, ["chien", "chat"]);
    // Three times the same GIF in a message: one send; with one more send
    // chien stays ahead.
    let target = UploadTarget::Channel {
        channel_id: general,
    };
    let mut uploads = Vec::new();
    for _ in 0..3 {
        let file = ("chat.gif", ImageFormat::Gif);
        uploads.push(upload_image(&mut alice, address, target, file, &chat).await);
    }
    alice.send(general, None, &uploads).await.unwrap();
    send_gif(&mut alice, general, chien_id, None).await.unwrap();
    assert_eq!(names(&mut alice).await, ["chien", "chat"]);
    server.shutdown().await;
}

/// `fetch_gifs`: the `ack` comes first, then the `gifs` that answers it.
#[tokio::test]
async fn the_page_follows_its_ack() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    assert_eq!(
        import(&mut admin, address, "chat", &gif_bytes("a")).await,
        Ok(())
    );
    assert_eq!(library(&mut admin).await.len(), 1);
    let request = FetchGifs {
        query: None,
        cursor: None,
    };
    let message = ClientMessage::Files(FileRequest::FetchGifs(request));
    admin.raw.send(500, message).await;
    let ack = admin.next().await;
    assert!(
        matches!(ack, ServerMessage::Ack { request_id } if request_id.0 == 500),
        "{ack:?}"
    );
    let page = admin.next().await;
    let ServerMessage::Gifs(page) = page else {
        panic!("gifs expected, got {page:?}");
    };
    assert_eq!((page.request_id.0, page.items.len()), (500, 1));
    server.shutdown().await;
}
