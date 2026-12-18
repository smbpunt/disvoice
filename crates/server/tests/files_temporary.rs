//! Image sends in a row against a real server (B1 of 18/12/2026): once the
//! database holds a few dozen files, attaching an image touches more pages
//! than SQLite keeps in memory for a savepoint. Without `temp_store =
//! MEMORY` it then opens a temporary file; a server that has no writable
//! temporary folder (the Docker image, `FROM scratch`) gets a disk I/O
//! error, SQLite ends the transaction itself, and every later send of the
//! same kind fails with `internal`.

mod common;
mod files_common;
mod raw_common;

use std::path::Path;
use std::time::SystemTime;

use common::{Client, config_with_admin, start_server};
use files_common::{Session, image, put};

const CHANNELS: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// Sends of the test: enough for the attach savepoint to outgrow its
/// in-memory journal (the first refusal came between the 47th and the 49th
/// send, under a macOS sandbox that denies every temporary folder).
const SENDS: usize = 60;

/// Last change of the folder: creating then erasing a file in it moves it.
fn modified(folder: &Path) -> SystemTime {
    std::fs::metadata(folder).unwrap().modified().unwrap()
}

/// Sends one image with its thumbnail, the way the client does: reserve,
/// file, thumbnail, then the message.
async fn send_image(alice: &mut Session, server: std::net::SocketAddr, rank: usize) {
    let general = alice.channel("général");
    let (bytes, thumbnail) = (format!("image {rank}"), format!("thumbnail {rank}"));
    let spec = image(
        &format!("IMG_{rank}.jpeg"),
        bytes.len() as u64,
        thumbnail.len() as u64,
    );
    let upload = alice.begin(general, spec).await.unwrap();
    let token = Some(&alice.token);
    let file = put(
        server,
        token,
        &format!("/uploads/{upload}"),
        bytes.as_bytes(),
    )
    .await;
    assert_eq!(file.status, 204, "file of image {rank}");
    let path = format!("/uploads/{upload}/thumbnail");
    let thumb = put(server, token, &path, thumbnail.as_bytes()).await;
    assert_eq!(thumb.status, 204, "thumbnail of image {rank}");
    let sent = alice.send(general, None, &[upload]).await;
    assert!(sent.is_ok(), "image {rank} refused: {sent:?}");
}

/// B1: sixty images in a row are all sent, and SQLite never needs a
/// temporary file for them. The folder of its temporary files is set for
/// this test process (`temp_store_directory`, global to SQLite): a file
/// created and erased there moves its date.
/// The setting is global to the process: keep this test alone in its file.
#[tokio::test]
async fn image_sends_in_a_row_need_no_temporary_file() {
    let temporary = tempfile::tempdir().unwrap();
    let sqlite = rusqlite::Connection::open_in_memory().unwrap();
    let folder = temporary.path().to_str().unwrap();
    sqlite
        .pragma_update(None, "temp_store_directory", folder)
        .unwrap();
    let before = modified(temporary.path());
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config_with_admin(&Client::new(), CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    for rank in 0..SENDS {
        send_image(&mut alice, address, rank).await;
    }
    server.shutdown().await;
    assert_eq!(
        modified(temporary.path()),
        before,
        "SQLite created a temporary file"
    );
}
