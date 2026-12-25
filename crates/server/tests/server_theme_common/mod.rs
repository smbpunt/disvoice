//! Tools for the tests of the theme of the server (T198): themes and images,
//! import as a client does (`begin_upload` for `theme_background`, `PUT`,
//! `set_server_theme`), remove it, hear of it, read it and download its
//! image.

#![allow(dead_code)]

use std::io::Cursor;
use std::net::SocketAddr;

use disvoice_protocol::{
    BackgroundDimensions, BackgroundFormat, BeginUpload, ClientMessage, ErrorCode, FileName,
    FileRequest, FileSize, FileToken, ServerMessage, ServerTheme, ThemeEvent, ThemeId,
    ThemeRequest, ThemeValues, UploadContent, UploadId, UploadSpec, UploadTarget,
};
use disvoice_theme::BuiltIn;
use image::{DynamicImage, ImageFormat, RgbImage};

use crate::files_common::{Response, Session, get, put};

/// Sides of the images of these tests.
pub const SIDES: (u32, u32) = (64, 36);

/// A theme one can import, named `name`, without image.
pub fn bare(name: &str) -> String {
    let name = format!("\"{name}\"");
    BuiltIn::Neon.source().replacen("\"Neon\"", &name, 1)
}

/// Same, naming an image.
pub fn pictured(name: &str) -> String {
    let image = "\n[backdrop.image]\nfile = \"fond.png\"\nveil = \"#101010 40%\"\n";
    let blobs = "\n[[backdrop.blobs]]";
    bare(name).replacen(blobs, &format!("{image}{blobs}"), 1)
}

/// An image of these sides, all of one colour, in this format.
pub fn image(format: BackgroundFormat, (width, height): (u32, u32), shade: u8) -> Vec<u8> {
    let format = match format {
        BackgroundFormat::Png => ImageFormat::Png,
        BackgroundFormat::Jpeg => ImageFormat::Jpeg,
    };
    let pixels = RgbImage::from_pixel(width, height, image::Rgb([shade, 20, 30]));
    let mut bytes = Cursor::new(Vec::new());
    let image = DynamicImage::ImageRgb8(pixels);
    image.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// A PNG of `SIDES`, told apart by `shade`.
pub fn png(shade: u8) -> Vec<u8> {
    image(BackgroundFormat::Png, SIDES, shade)
}

/// A PNG of `SIDES` followed by a filler, `size` bytes in all: what follows
/// the image is never read.
pub fn heavy_png(size: usize, shade: u8) -> Vec<u8> {
    let mut bytes = png(shade);
    assert!(bytes.len() <= size, "room for the image");
    bytes.resize(size, shade);
    bytes
}

/// `begin_upload` of a background image of `size` bytes; `upload_ready`
/// follows the `ack`.
pub async fn begin_as(
    session: &mut Session,
    size: usize,
    format: BackgroundFormat,
    (width, height): (u32, u32),
) -> Result<UploadId, ErrorCode> {
    let spec = UploadSpec {
        name: FileName::new("fond").unwrap(),
        size: FileSize::new(size as u64).unwrap(),
        content: UploadContent::Background {
            format,
            dimensions: BackgroundDimensions::new(width.into(), height.into()).unwrap(),
        },
    };
    let begin = BeginUpload::new(UploadTarget::ThemeBackground, spec).unwrap();
    let request = ClientMessage::Files(FileRequest::BeginUpload(begin));
    session.ask(request).await.0?;
    let ready = session
        .wait_for(|message| matches!(message, ServerMessage::UploadReady { .. }))
        .await;
    let ServerMessage::UploadReady { upload_id, .. } = ready else {
        unreachable!()
    };
    Ok(upload_id)
}

/// `begin_upload` of a PNG of `SIDES`.
pub async fn begin(session: &mut Session, size: usize) -> Result<UploadId, ErrorCode> {
    begin_as(session, size, BackgroundFormat::Png, SIDES).await
}

/// Sends the bytes of `upload`, as `session`.
pub async fn fill(session: &Session, server: SocketAddr, upload: UploadId, bytes: &[u8]) -> u16 {
    let path = format!("/uploads/{upload}");
    let sent = put(server, Some(&session.token), &path, bytes).await;
    sent.status
}

/// Reserves then sends `bytes`, announced as a PNG of `SIDES`; the upload.
pub async fn send(session: &mut Session, server: SocketAddr, bytes: &[u8]) -> UploadId {
    let upload = begin(session, bytes.len()).await.unwrap();
    assert_eq!(fill(session, server, upload, bytes).await, 204);
    upload
}

/// The request `set_server_theme`.
pub fn set_request(values: &str, background: Option<UploadId>) -> ClientMessage {
    ClientMessage::Theme(ThemeRequest::SetServerTheme {
        values: ThemeValues::new(values).unwrap(),
        background,
    })
}

/// `set_server_theme`; the answer and the messages received before it.
pub async fn set(
    session: &mut Session,
    values: &str,
    background: Option<UploadId>,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    session.ask(set_request(values, background)).await
}

/// `remove_server_theme`; the answer and the messages received before it.
pub async fn remove(session: &mut Session) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = ClientMessage::Theme(ThemeRequest::RemoveServerTheme);
    session.ask(request).await
}

/// `fetch_server_theme`; the theme, and the messages received before it.
pub async fn fetch_after(session: &mut Session) -> (Option<ServerTheme>, Vec<ServerMessage>) {
    let request = ClientMessage::Theme(ThemeRequest::FetchServerTheme);
    let (answer, mut before) = session.ask(request).await;
    assert_eq!(answer, Ok(()));
    let answered = before.iter().position(is_answer);
    assert_eq!(answered, None, "the answer comes after the ack");
    loop {
        match session.next().await {
            ServerMessage::Theme(ThemeEvent::ServerTheme { theme, .. }) => return (theme, before),
            other => before.push(other),
        }
    }
}

fn is_answer(message: &ServerMessage) -> bool {
    matches!(
        message,
        ServerMessage::Theme(ThemeEvent::ServerTheme { .. })
    )
}

/// `fetch_server_theme`: the theme alone.
pub async fn fetch(session: &mut Session) -> Option<ServerTheme> {
    fetch_after(session).await.0
}

/// The theme `server_theme_changed` gives, if `message` is one.
pub fn changed(message: &ServerMessage) -> Option<Option<ThemeId>> {
    match message {
        ServerMessage::Theme(ThemeEvent::ServerThemeChanged { theme }) => Some(*theme),
        _ => None,
    }
}

/// Every theme announced among `messages`, in order.
pub fn changes(messages: &[ServerMessage]) -> Vec<Option<ThemeId>> {
    messages.iter().filter_map(changed).collect()
}

/// The next `server_theme_changed`.
pub async fn next_change(session: &mut Session) -> Option<ThemeId> {
    let message = session.wait_for(|m| changed(m).is_some()).await;
    changed(&message).expect("server_theme_changed")
}

/// Gives the server this theme, as `admin`, with this image if any; its
/// identifier, the last one `admin` heard and the one they read.
pub async fn give(
    admin: &mut Session,
    server: SocketAddr,
    name: &str,
    image: Option<&[u8]>,
) -> ThemeId {
    let (values, upload) = match image {
        Some(bytes) => (pictured(name), Some(send(admin, server, bytes).await)),
        None => (bare(name), None),
    };
    let (answer, mut heard) = set(admin, &values, upload).await;
    assert_eq!(answer, Ok(()));
    let (theme, before) = fetch_after(admin).await;
    heard.extend(before);
    let theme = theme.expect("a theme").id;
    assert_eq!(changes(&heard).last(), Some(&Some(theme)));
    theme
}

/// `GET /themes/<id>` with `token`.
pub async fn download(server: SocketAddr, token: Option<&FileToken>, id: ThemeId) -> Response {
    get(server, token, &format!("/themes/{id}")).await
}

/// The server has this theme: `welcome` of a newcomer aside, its values are
/// read by `session` and its image is served whole, or not at all.
pub async fn assert_theme(
    session: &mut Session,
    server: SocketAddr,
    (id, values): (ThemeId, &str),
    image: Option<&[u8]>,
) {
    let theme = fetch(session).await.expect("a theme");
    assert_eq!((theme.id, theme.values.as_str()), (id, values));
    let served = download(server, Some(&session.token), id).await;
    match image {
        Some(bytes) => {
            let background = theme.background.expect("a background");
            assert_eq!(background.size.get(), bytes.len() as u64);
            assert_eq!((served.status, served.body.as_slice()), (200, bytes));
        }
        None => {
            assert_eq!(theme.background, None);
            assert_eq!(served.status, 404);
        }
    }
}
