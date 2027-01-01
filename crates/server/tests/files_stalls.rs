//! A download whose client does not read, against a real server (F232,
//! `docs/PROTOCOL.md`): cut when its session closes, and after the idle
//! delay without progress; a moderated session loses its token.

mod common;
mod files_common;
mod raw_common;

use std::net::SocketAddr;
use std::path::Path;
use std::time::Duration;

use common::settings::{Whom, allow, set_in};
use common::{Client, config, config_with_admin, start, start_server};
use disvoice_protocol::{
    BanDuration, ChannelAction, ClientMessage, DEFAULT_MAX_FILE_BYTES, FileId, FileToken,
};
use disvoice_server::{RunningServer, ServerOptions};
use files_common::{Session, bearer, get};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";
/// Larger than what the sockets hold: the server stays stuck writing.
const SIZE: usize = DEFAULT_MAX_FILE_BYTES as usize;

/// Sends a file of `SIZE` bytes and returns it.
async fn big_file(session: &mut Session, address: SocketAddr) -> FileId {
    let general = session.channel("général");
    let bytes = vec![7; SIZE];
    let upload = session.upload(address, general, "gros.bin", &bytes).await;
    let message = session.send(general, None, &[upload]).await.unwrap();
    message.content.attachments()[0].id
}

/// Asks for file `id` without reading the answer.
async fn unread_get(
    address: SocketAddr,
    token: &FileToken,
    id: FileId,
) -> impl AsyncReadExt + Unpin {
    let mut stream = raw_common::tls(address).await;
    let head = format!(
        "GET /files/{id} HTTP/1.1\r\nHost: t\r\n{}\r\n",
        bearer(Some(token))
    );
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.flush().await.unwrap();
    stream
}

/// Bytes still delivered once the connection ends; panics if it does not
/// end within 5 s.
async fn left_until_closed(mut stream: impl AsyncReadExt + Unpin) -> usize {
    let mut received = Vec::new();
    let read = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(&mut received));
    assert!(read.await.is_ok(), "connection closed within 5 s");
    received.len()
}

async fn server_with_idle(data: &Path, idle: Duration) -> RunningServer {
    let options = ServerOptions {
        transfer_idle_timeout: idle,
        ..ServerOptions::new(config(CHANNELS), data.to_path_buf())
    };
    start(options).await.unwrap()
}

/// The session closes during a download its client does not read: the
/// connection is cut at once, the file not delivered.
#[tokio::test]
async fn a_closed_session_cuts_its_stuck_download() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let id = big_file(&mut alice, address).await;
    let token = alice.token;
    let stream = unread_get(address, &token, id).await;
    // Long enough for the server to fill the buffers and stop writing.
    tokio::time::sleep(Duration::from_secs(2)).await;
    drop(alice);
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(left_until_closed(stream).await < SIZE, "download cut");
    server.shutdown().await;
}

/// F607: a download begun before the channel is lost goes to its end; another
/// is refused.
#[tokio::test]
async fn a_download_begun_outlives_the_channel() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let alice = Session::open(address, &Client::new(), "alice").await;
    let id = big_file(&mut chief, address).await;
    let mut stream = unread_get(address, &alice.token, id).await;
    // The answer has begun: her right was read.
    let first = stream.read_u8().await.unwrap();
    let general = chief.channel("général");
    let reserve = set_in(general, allow(ChannelAction::View, Whom::Admins));
    assert_eq!(chief.ask(reserve).await.0, Ok(()));
    let path = format!("/files/{id}");
    let again = get(address, Some(&alice.token), &path).await;
    assert_eq!((first, again.status), (b'H', 404));
    let mut rest = vec![0; SIZE];
    let whole = tokio::time::timeout(Duration::from_secs(5), stream.read_exact(&mut rest));
    assert!(whole.await.unwrap().is_ok(), "the whole file");
    server.shutdown().await;
}

/// No byte taken for the idle delay: the download is cut, and its slot
/// freed.
#[tokio::test]
async fn a_download_without_progress_is_cut() {
    let data = tempfile::tempdir().unwrap();
    let server = server_with_idle(data.path(), Duration::from_secs(2)).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let id = big_file(&mut alice, address).await;
    let mut stuck = Vec::new();
    for _ in 0..4 {
        stuck.push(unread_get(address, &alice.token, id).await);
    }
    tokio::time::sleep(Duration::from_millis(4_500)).await;
    for stream in stuck {
        assert!(left_until_closed(stream).await < SIZE, "download cut");
    }
    let path = format!("/files/{id}");
    let again = get(address, Some(&alice.token), &path).await;
    assert_eq!((again.status, again.body.len()), (200, SIZE), "slots freed");
    server.shutdown().await;
}

/// F230: a kicked or banned member's token is refused at once (`401`).
#[tokio::test]
async fn moderation_revokes_the_token() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut chief = Session::open(address, &admin, "chef").await;
    let orders = [
        |user_id| ClientMessage::Kick { user_id },
        |user_id| ClientMessage::Ban {
            user_id,
            duration: BanDuration::Permanent,
        },
    ];
    for (index, order) in orders.into_iter().enumerate() {
        let member = Session::open(address, &Client::new(), &format!("m{index}")).await;
        let token = member.token;
        assert_eq!(get(address, Some(&token), "/files/1").await.status, 404);
        assert_eq!(chief.ask(order(member.user_id)).await.0, Ok(()));
        let mut status = 0;
        for _ in 0..50 {
            status = get(address, Some(&token), "/files/1").await.status;
            if status == 401 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert_eq!(status, 401, "token of a moderated session");
    }
    server.shutdown().await;
}
