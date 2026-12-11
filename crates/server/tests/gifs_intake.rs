//! What enters the GIF library, against a real server (F249, F251): a GIF
//! sent in a channel open to all, once per content, named after its file;
//! nothing from a reserved channel, nothing that is a GIF by its name only;
//! a removed GIF does not come back alone, an import brings it back. "The
//! most sent" first (F250).

mod common;
mod files_common;
mod gifs_common;
mod raw_common;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{ErrorCode, ImageFormat, UploadTarget};
use files_common::{Session, image, put};
use gifs_common::{
    gif_bytes, gif_named, import, import_upload, names, post_gif, remove, upload_image,
};

const CHANNELS: &str = "\
[[channels]]\nname = \"général\"\ntype = \"text\"\n\
[[channels]]\nname = \"secret\"\ntype = \"text\"\naudience = \"admins\"\n";

/// F249: a GIF sent in an open channel enters, named after its file; sent
/// again, under another name too, it stays one entry.
#[tokio::test]
async fn a_gif_from_an_open_channel_enters_once() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    let secret = admin.channel("secret");
    post_gif(
        &mut alice,
        address,
        general,
        "chat qui danse.gif",
        &gif_bytes("a"),
    )
    .await;
    post_gif(
        &mut alice,
        address,
        general,
        "autre nom.gif",
        &gif_bytes("a"),
    )
    .await;
    post_gif(&mut admin, address, secret, "réservé.gif", &gif_bytes("b")).await;
    assert_eq!(names(&mut alice).await, ["chat qui danse"]);
    server.shutdown().await;
}

/// F249: a file that is a GIF by its name or its announce only does not
/// enter; neither does a real GIF announced as another image or as a file.
#[tokio::test]
async fn only_a_real_gif_enters() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    // Announced as a GIF, but its bytes are a PNG's.
    post_gif(
        &mut alice,
        address,
        general,
        "faux.gif",
        b"\x89PNG\r\n\x1a\nxx",
    )
    .await;
    // One byte off the signature.
    post_gif(&mut alice, address, general, "presque.gif", b"GIF89b-x").await;
    // A real GIF announced as a PNG.
    let target = UploadTarget::Channel {
        channel_id: general,
    };
    let png = ("png.gif", ImageFormat::Png);
    let upload = upload_image(&mut alice, address, target, png, &gif_bytes("c")).await;
    alice.send(general, None, &[upload]).await.unwrap();
    // A real GIF sent as a plain file.
    let plain = alice
        .upload(address, general, "fichier.gif", &gif_bytes("d"))
        .await;
    alice.send(general, None, &[plain]).await.unwrap();
    assert!(names(&mut alice).await.is_empty());
    // GIF87a is a GIF too.
    post_gif(&mut alice, address, general, "ancien.gif", b"GIF87a-old").await;
    assert_eq!(names(&mut alice).await, ["ancien"]);
    server.shutdown().await;
}

/// F249, F251: a removed GIF sent again stays out; imported, it is back.
#[tokio::test]
async fn a_removed_gif_comes_back_by_import_only() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    post_gif(&mut alice, address, general, "chat.gif", &gif_bytes("a")).await;
    let chat = gif_named(&mut alice, "chat").await;
    assert_eq!(remove(&mut admin, chat.clone()).await, Ok(()));
    assert_eq!(remove(&mut admin, chat).await, Err(ErrorCode::NotFound));
    post_gif(&mut alice, address, general, "chat.gif", &gif_bytes("a")).await;
    assert!(names(&mut alice).await.is_empty());
    assert_eq!(
        import(&mut admin, address, "revenu", &gif_bytes("a")).await,
        Ok(())
    );
    assert_eq!(names(&mut alice).await, ["revenu"]);
    server.shutdown().await;
}

/// F250: the most sent first, by the GIFs sent from the channels and from
/// the library.
#[tokio::test]
async fn the_most_sent_come_first() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let general = alice.channel("général");
    assert_eq!(
        import(&mut admin, address, "importé", &gif_bytes("i")).await,
        Ok(())
    );
    post_gif(
        &mut alice,
        address,
        general,
        "une fois.gif",
        &gif_bytes("a"),
    )
    .await;
    for _ in 0..3 {
        post_gif(&mut alice, address, general, "trois.gif", &gif_bytes("b")).await;
    }
    for _ in 0..2 {
        post_gif(&mut alice, address, general, "deux.gif", &gif_bytes("c")).await;
    }
    assert_eq!(
        names(&mut alice).await,
        ["trois", "deux", "une fois", "importé"]
    );
    let imported = gif_named(&mut alice, "importé").await;
    for _ in 0..4 {
        gifs_common::send_gif(&mut alice, general, imported.clone(), None)
            .await
            .unwrap();
    }
    assert_eq!(
        names(&mut alice).await,
        ["importé", "trois", "deux", "une fois"]
    );
    server.shutdown().await;
}

/// F251: an import is for admins, of a GIF image whose bytes are a GIF's,
/// once received whole; a refused import leaves the upload pending.
#[tokio::test]
async fn an_import_takes_a_whole_gif_from_an_admin() {
    let data = tempfile::tempdir().unwrap();
    let admin_client = Client::new();
    let server = start_server(config_with_admin(&admin_client, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let mut admin = Session::open(address, &admin_client, "admin").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let target = UploadTarget::GifLibrary;
    let spec = gifs_common::gif_spec("a.gif", 7, ImageFormat::Gif);
    let refused = gifs_common::begin(&mut alice, target, spec.clone()).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let png = gifs_common::begin(&mut admin, target, image("a.png", 7, 3)).await;
    assert_eq!(png, Err(ErrorCode::NotAGif));
    let upload = gifs_common::begin(&mut admin, target, spec).await.unwrap();
    let early = import_upload(&mut admin, upload, "tôt").await;
    assert_eq!(early, Err(ErrorCode::UploadIncomplete));
    let path = format!("/uploads/{upload}");
    assert_eq!(
        put(address, Some(&admin.token), &path, b"NOTGIF!")
            .await
            .status,
        204
    );
    let thumbnail = format!("/uploads/{upload}/thumbnail");
    let sent = put(
        address,
        Some(&admin.token),
        &thumbnail,
        gifs_common::THUMBNAIL,
    )
    .await;
    assert_eq!(sent.status, 204);
    assert_eq!(
        import_upload(&mut admin, upload, "faux").await,
        Err(ErrorCode::NotAGif)
    );
    let general = admin.channel("général");
    let elsewhere = admin.send(general, None, &[upload]).await;
    assert_eq!(
        elsewhere,
        Err(ErrorCode::UnknownUpload),
        "not for a channel"
    );
    assert!(names(&mut admin).await.is_empty());
    server.shutdown().await;
}
