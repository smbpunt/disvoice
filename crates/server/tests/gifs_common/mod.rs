//! Tools for the GIF library tests: GIF contents, GIF uploads in a channel
//! or for the library, and the library requests.

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    BeginUpload, ChannelId, ChatMessage, ClientMessage, ErrorCode, FetchGifs, FileName,
    FileRequest, FileSize, GifCursor, GifId, GifItem, GifLibraryState, GifName, GifPage,
    ImageFormat, ImportGif, MessageId, PixelSize, RenameGif, SearchQuery, SendGif, ServerMessage,
    ThumbnailSize, UploadContent, UploadId, UploadSpec, UploadTarget,
};

use crate::files_common::{Session, put};

/// Thumbnail of every GIF of the tests.
pub const THUMBNAIL: &[u8] = b"min";

/// A GIF content: the GIF89a signature, then `tag`.
pub fn gif_bytes(tag: &str) -> Vec<u8> {
    let mut bytes = b"GIF89a".to_vec();
    bytes.extend_from_slice(tag.as_bytes());
    bytes
}

/// A real GIF of `width` × `height` pixels, one opaque frame per colour
/// (RGB), each filling its logical screen.
pub fn real_gif(width: u16, height: u16, colours: &[[u8; 3]]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = gif::Encoder::new(&mut out, width, height, &[]).unwrap();
        for [r, g, b] in colours {
            let pixels = usize::from(width) * usize::from(height);
            let mut rgba = [*r, *g, *b, u8::MAX].repeat(pixels);
            let frame = gif::Frame::from_rgba_speed(width, height, &mut rgba, 10);
            encoder.write_frame(&frame).unwrap();
        }
    }
    out
}

/// A GIF image of `size` bytes, with the thumbnail of the tests.
pub fn gif_spec(name: &str, size: u64, format: ImageFormat) -> UploadSpec {
    UploadSpec {
        name: FileName::new(name).unwrap(),
        size: FileSize::new(size).unwrap(),
        content: UploadContent::Image {
            format,
            width: PixelSize::new(320).unwrap(),
            height: PixelSize::new(240).unwrap(),
            thumbnail_size: ThumbnailSize::new(THUMBNAIL.len() as u64).unwrap(),
        },
    }
}

/// `begin_upload` toward `target`; `upload_ready` follows the `ack`.
pub async fn begin(
    session: &mut Session,
    target: UploadTarget,
    file: UploadSpec,
) -> Result<UploadId, ErrorCode> {
    let request = FileRequest::BeginUpload(BeginUpload::new(target, file).unwrap());
    session.ask(ClientMessage::Files(request)).await.0?;
    let ready = session
        .wait_for(|message| matches!(message, ServerMessage::UploadReady { .. }))
        .await;
    let ServerMessage::UploadReady { upload_id, .. } = ready else {
        unreachable!()
    };
    Ok(upload_id)
}

/// Sends the file and the thumbnail of an upload.
pub async fn transfer(session: &Session, server: SocketAddr, upload: UploadId, bytes: &[u8]) {
    for (part, body) in [("", bytes), ("/thumbnail", THUMBNAIL)] {
        let path = format!("/uploads/{upload}{part}");
        let status = put(server, Some(&session.token), &path, body).await.status;
        assert_eq!(status, 204, "{path}");
    }
}

/// Uploads `bytes` announced as an image of `format` named `name` toward
/// `target`.
pub async fn upload_image(
    session: &mut Session,
    server: SocketAddr,
    target: UploadTarget,
    (name, format): (&str, ImageFormat),
    bytes: &[u8],
) -> UploadId {
    let spec = gif_spec(name, bytes.len() as u64, format);
    let upload = begin(session, target, spec).await.unwrap();
    transfer(session, server, upload, bytes).await;
    upload
}

/// Sends `bytes` as a GIF image named `name` in `channel`.
pub async fn post_gif(
    session: &mut Session,
    server: SocketAddr,
    channel_id: ChannelId,
    name: &str,
    bytes: &[u8],
) -> ChatMessage {
    let target = UploadTarget::Channel { channel_id };
    let upload = upload_image(session, server, target, (name, ImageFormat::Gif), bytes).await;
    session.send(channel_id, None, &[upload]).await.unwrap()
}

/// Uploads `bytes` for the library then imports them as `name`.
pub async fn import(
    admin: &mut Session,
    server: SocketAddr,
    name: &str,
    bytes: &[u8],
) -> Result<(), ErrorCode> {
    let target = UploadTarget::GifLibrary;
    let file = (format!("{name}.gif"), ImageFormat::Gif);
    let upload = upload_image(admin, server, target, (&file.0, file.1), bytes).await;
    import_upload(admin, upload, name).await
}

/// `import_gif` of an upload.
pub async fn import_upload(
    admin: &mut Session,
    upload_id: UploadId,
    name: &str,
) -> Result<(), ErrorCode> {
    let name = GifName::new(name).unwrap();
    let request = FileRequest::ImportGif(ImportGif { upload_id, name });
    admin.ask(ClientMessage::Files(request)).await.0
}

/// `fetch_gifs`: the page, or the refusal.
pub async fn fetch_page(
    session: &mut Session,
    query: Option<&str>,
    cursor: Option<GifCursor>,
) -> Result<GifPage, ErrorCode> {
    let query = query.map(|text| SearchQuery::new(text).unwrap());
    let request = FileRequest::FetchGifs(FetchGifs { query, cursor });
    session.ask(ClientMessage::Files(request)).await.0?;
    let page = session
        .wait_for(|message| matches!(message, ServerMessage::Gifs(_)))
        .await;
    let ServerMessage::Gifs(page) = page else {
        unreachable!()
    };
    Ok(page)
}

/// All the GIFs of the most sent, page after page.
pub async fn library(session: &mut Session) -> Vec<GifItem> {
    let mut all = Vec::new();
    let mut cursor = None;
    loop {
        let page = fetch_page(session, None, cursor).await.unwrap();
        all.extend(page.items);
        match page.next {
            Some(next) => cursor = Some(next),
            None => return all,
        }
    }
}

/// Names of the GIFs of the library, the most sent first.
pub async fn names(session: &mut Session) -> Vec<String> {
    let all = library(session).await.into_iter();
    all.map(|gif| gif.name.as_str().to_owned()).collect()
}

/// The GIF of this name.
pub async fn gif_named(session: &mut Session, name: &str) -> GifId {
    let all = library(session).await.into_iter();
    let found = all.into_iter().find(|gif| gif.name.as_str() == name);
    found.unwrap_or_else(|| panic!("GIF {name} missing")).id
}

/// `send_gif`: the created message, or the refusal.
pub async fn send_gif(
    session: &mut Session,
    channel_id: ChannelId,
    gif_id: GifId,
    reply_to: Option<MessageId>,
) -> Result<ChatMessage, ErrorCode> {
    let request = FileRequest::SendGif(SendGif {
        channel_id,
        gif_id,
        reply_to,
    });
    session.ask(ClientMessage::Files(request)).await.0?;
    let created = session
        .wait_for(|message| matches!(message, ServerMessage::MessageCreated { .. }))
        .await;
    let ServerMessage::MessageCreated { message } = created else {
        unreachable!()
    };
    Ok(message)
}

/// `rename_gif`.
pub async fn rename(session: &mut Session, gif_id: GifId, name: &str) -> Result<(), ErrorCode> {
    let name = GifName::new(name).unwrap();
    let request = FileRequest::RenameGif(RenameGif { gif_id, name });
    session.ask(ClientMessage::Files(request)).await.0
}

/// `remove_gif`.
pub async fn remove(session: &mut Session, gif_id: GifId) -> Result<(), ErrorCode> {
    let request = FileRequest::RemoveGif { gif_id };
    session.ask(ClientMessage::Files(request)).await.0
}

/// `set_gif_library`.
pub async fn set_library(session: &mut Session, state: GifLibraryState) -> Result<(), ErrorCode> {
    let request = FileRequest::SetGifLibrary { state };
    session.ask(ClientMessage::Files(request)).await.0
}
