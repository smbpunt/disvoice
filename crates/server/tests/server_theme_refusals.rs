//! What a dishonest admin sends, against a real server (T198, F507): values
//! that are no theme, images that are not what was announced, values and
//! image that do not go together. Whatever the refusal, the previous theme
//! stays, its image is served, and nobody hears anything.

mod common;
mod files_common;
mod raw_common;
mod server_theme_common;
mod storage_common;
mod support;

use std::net::SocketAddr;

use common::{Client, config_with_admin, start_server};
use disvoice_protocol::{
    BackgroundFormat, ErrorCode, MAX_THEME_BACKGROUND_BYTES, MAX_THEME_BYTES, ThemeId,
    UPLOAD_TTL_SECS, UploadId,
};
use files_common::{Session, bearer, exchange, stored_files};
use server_theme_common::{
    SIDES, assert_theme, bare, begin, begin_as, changes, fetch_after, fill, give, heavy_png, image,
    pictured, png, send, set,
};

/// The theme in place: its identifier, its values and its image.
struct Kept {
    id: ThemeId,
    values: String,
    image: Vec<u8>,
}

impl Kept {
    /// Gives the server a theme with an image.
    async fn new(root: &mut Session, server: SocketAddr) -> Self {
        let image = png(1);
        let id = give(root, server, "Braise", Some(&image)).await;
        let values = pictured("Braise");
        Self { id, values, image }
    }

    /// It is still there, whole, and `session` heard of no other.
    async fn check(&self, session: &mut Session, server: SocketAddr) {
        let kept = (self.id, self.values.as_str());
        let (theme, before) = fetch_after(session).await;
        assert_eq!(theme.map(|theme| theme.id), Some(self.id));
        assert!(changes(&before).iter().all(|heard| *heard == Some(self.id)));
        assert_theme(session, server, kept, Some(&self.image)).await;
    }
}

/// F507: the values are checked by the code of the client; a single key
/// missing, unknown or wrong is enough, and the image they name must be
/// given, and the reverse.
#[tokio::test]
async fn hostile_values_leave_the_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let kept = Kept::new(&mut root, address).await;
    let upload = send(&mut root, address, &png(2)).await;
    let good = pictured("Givre");
    let edited = |from: &str, to: &str| {
        let text = good.replacen(from, to, 1);
        assert_ne!(text, good, "{from}");
        text
    };
    for values in [
        "a".repeat(MAX_THEME_BYTES),
        "[".repeat(MAX_THEME_BYTES),
        "é".repeat(MAX_THEME_BYTES / 2),
        "\n".to_owned(),
        "name = \"Givre\"".to_owned(),
        edited("format = 1\n", ""),
        edited("format = 1", "format = 2"),
        edited("format = 1", "format = -1"),
        edited("format = 1", "format = 1\nurl = \"http://x\""),
        edited("\"Givre\"", "\"Clair\""),
        edited("\"Givre\"", "\"a\\u202Eb\""),
        edited("\"#0E0F13\"", "\"red\""),
        edited("\"fond.png\"", "\"../fond.png\""),
        edited("\"#101010 40%\"", "\"#101010 29%\""),
        // The upload is there, and the values name no image.
        bare("Givre"),
    ] {
        let refused = set(&mut root, &values, Some(upload)).await.0;
        assert_eq!(refused, Err(ErrorCode::InvalidTheme), "{values:.60}");
    }
    // The values name an image, and there is no upload.
    let refused = set(&mut root, &good, None).await.0;
    assert_eq!(refused, Err(ErrorCode::InvalidTheme));
    kept.check(&mut bob, address).await;
    // Wrong values and an unknown upload: the values are told first.
    let unknown = UploadId::new(999).ok();
    let refused = set(&mut root, "a", unknown).await.0;
    assert_eq!(refused, Err(ErrorCode::InvalidTheme));
    let refused = set(&mut root, &good, unknown).await.0;
    assert_eq!(refused, Err(ErrorCode::UnknownUpload));
    kept.check(&mut bob, address).await;
    // The values fixed, the same upload serves.
    assert_eq!(set(&mut root, &good, Some(upload)).await.0, Ok(()));
    server.shutdown().await;
}

/// F507: the image must be the one announced, by its first bytes and by its
/// header; a file that is not is erased with its upload.
#[tokio::test]
async fn hostile_images_leave_the_theme() {
    use BackgroundFormat::{Jpeg, Png};
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    let kept = Kept::new(&mut root, address).await;
    let values = pictured("Givre");
    let good = png(2);
    let mut forged = good.clone();
    forged[19] += 1;
    let (width, height) = SIDES;
    for (what, bytes, format, sides) in [
        ("another width", good.clone(), Png, (width + 1, height)),
        ("another height", good.clone(), Png, (width, height - 1)),
        ("sides swapped", good.clone(), Png, (height, width)),
        ("a width rewritten", forged, Png, (width + 1, height)),
        ("a PNG said JPEG", good.clone(), Jpeg, SIDES),
        ("a JPEG said PNG", image(Jpeg, SIDES, 2), Png, SIDES),
        ("a larger image", image(Png, (3_000, 10), 2), Png, SIDES),
        ("a GIF", b"GIF89a\x40\0\x24\0\0\0\0;".to_vec(), Png, SIDES),
        ("a WebP", b"RIFF\x24\0\0\0WEBPVP8 ".to_vec(), Png, SIDES),
        ("a text", b"<svg onload=alert(1)>".to_vec(), Jpeg, SIDES),
        ("a signature alone", good[..8].to_vec(), Png, SIDES),
        ("a header cut", good[..20].to_vec(), Png, SIDES),
        (
            "a header cut",
            image(Jpeg, SIDES, 2)[..6].to_vec(),
            Jpeg,
            SIDES,
        ),
        ("one byte", vec![0], Png, SIDES),
    ] {
        let upload = begin_as(&mut root, bytes.len(), format, sides).await;
        let upload = upload.unwrap();
        assert_eq!(fill(&root, address, upload, &bytes).await, 204, "{what}");
        let refused = set(&mut root, &values, Some(upload)).await.0;
        assert_eq!(refused, Err(ErrorCode::NotAnImage), "{what}");
        assert_eq!(stored_files(data.path()), 1, "{what} is erased");
        let again = set(&mut root, &values, Some(upload)).await.0;
        assert_eq!(again, Err(ErrorCode::UnknownUpload), "{what}");
    }
    kept.check(&mut bob, address).await;
    server.shutdown().await;
}

/// F507: the weight is bounded when announced, and what is received has the
/// weight announced; an import before the end of the upload is refused.
#[tokio::test]
async fn the_weight_of_an_image_is_bounded() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let kept = Kept::new(&mut root, address).await;
    let most = usize::try_from(MAX_THEME_BACKGROUND_BYTES).unwrap();
    let refused = begin(&mut root, most + 1).await;
    assert_eq!(refused, Err(ErrorCode::BackgroundTooLarge));
    let heavy = heavy_png(most, 2);
    let upload = begin(&mut root, most).await.unwrap();
    let values = pictured("Givre");
    let early = set(&mut root, &values, Some(upload)).await.0;
    assert_eq!(early, Err(ErrorCode::UploadIncomplete));
    // Announced as 1 MiB, sent as something else.
    assert_eq!(fill(&root, address, upload, &heavy[1..]).await, 413);
    let cut = format!(
        "PUT /uploads/{upload} HTTP/1.1\r\nHost: x\r\n{}Content-Length: {most}\r\n\r\nabc",
        bearer(Some(&root.token))
    );
    let reply = tokio::time::timeout(
        std::time::Duration::from_millis(300),
        exchange(address, cut.as_bytes()),
    );
    assert!(reply.await.is_err(), "the rest is awaited");
    let early = set(&mut root, &values, Some(upload)).await.0;
    assert_eq!(early, Err(ErrorCode::UploadIncomplete));
    kept.check(&mut root, address).await;

    let mut status = 409;
    for _ in 0..50 {
        // The part cut above is let go on its own task.
        status = fill(&root, address, upload, &heavy).await;
        if status != 409 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert_eq!(status, 204);
    assert_eq!(set(&mut root, &values, Some(upload)).await.0, Ok(()));
    let (theme, _) = fetch_after(&mut root).await;
    let id = theme.unwrap().id;
    assert_theme(&mut root, address, (id, &values), Some(&heavy)).await;
    server.shutdown().await;
}

/// F233: an upload whose 10 minutes are over is unknown, whether it was
/// swept or not; the theme stays.
#[tokio::test]
async fn an_expired_upload_leaves_the_theme() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let config = config_with_admin(&admin, "");
    let (server, clock) = storage_common::start_server(config, data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let kept = Kept::new(&mut root, address).await;
    let upload = send(&mut root, address, &png(2)).await;
    clock.advance_seconds(i64::try_from(UPLOAD_TTL_SECS).unwrap());
    let refused = set(&mut root, &pictured("Givre"), Some(upload)).await.0;
    assert_eq!(refused, Err(ErrorCode::UnknownUpload));
    kept.check(&mut root, address).await;
    server.shutdown().await;
}
