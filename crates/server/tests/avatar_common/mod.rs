//! Tools for the profile picture tests (T108): send a picture as a client
//! does (`begin_upload` for `avatar`, `PUT`, `set_avatar`), remove one,
//! download one, and files that start like a PNG, a JPEG or a WebP.

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    AvatarFormat, AvatarId, AvatarPixels, BeginUpload, ClientMessage, ConfigEvent, ConfigRequest,
    ConfigText, DeletionPolicy, ErrorCode, FeatureState, FileName, FileRequest, FileSize,
    FileToken, ProfileEvent, ProfileModeration, ProfileRequest, ServerMessage, UploadContent,
    UploadId, UploadSpec, UploadTarget, UserId,
};

use crate::files_common::{Response, Session, bearer, get, put};
use crate::raw_common::tls;

/// One text channel open to everyone.
pub const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"\n";

/// Largest picture accepted (F298).
pub const MAX: usize = 262_144;

/// `size` bytes starting with `head`, then a filler.
fn starting_with(head: &[u8], size: usize, filler: u8) -> Vec<u8> {
    let mut bytes = head.to_vec();
    bytes.resize(size.max(head.len()), filler);
    bytes
}

/// A file of `size` bytes that starts like a PNG.
pub fn png(size: usize, filler: u8) -> Vec<u8> {
    starting_with(b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR", size, filler)
}

/// A file of `size` bytes that starts like a JPEG.
pub fn jpeg(size: usize, filler: u8) -> Vec<u8> {
    starting_with(b"\xff\xd8\xff\xe0\0\x10JFIF\0", size, filler)
}

/// A file of `size` bytes that starts like a WebP.
pub fn webp(size: usize, filler: u8) -> Vec<u8> {
    starting_with(b"RIFF\x24\0\0\0WEBPVP8 ", size, filler)
}

/// A picture of `size` bytes, announced as a square PNG of 256 pixels.
pub fn announced(size: usize) -> UploadSpec {
    UploadSpec {
        name: FileName::new("moi.png").unwrap(),
        size: FileSize::new(size as u64).unwrap(),
        content: UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(256).unwrap(),
        },
    }
}

/// `begin_upload` of a picture of `size` bytes; `upload_ready` follows the
/// `ack`.
pub async fn begin(session: &mut Session, size: usize) -> Result<UploadId, ErrorCode> {
    let begin = BeginUpload::new(UploadTarget::Avatar, announced(size)).unwrap();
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

/// Reserves then sends `bytes` as a picture; returns the upload.
pub async fn send(session: &mut Session, server: SocketAddr, bytes: &[u8]) -> UploadId {
    let upload = begin(session, bytes.len()).await.unwrap();
    let path = format!("/uploads/{upload}");
    let sent = put(server, Some(&session.token), &path, bytes).await;
    assert_eq!(sent.status, 204, "picture received");
    upload
}

/// `set_avatar`; the answer and the messages received before it.
pub async fn set(
    session: &mut Session,
    upload_id: UploadId,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = ProfileRequest::SetAvatar { upload_id };
    session.ask(ClientMessage::Profile(request)).await
}

/// `remove_avatar`; the answer and the messages received before it.
pub async fn remove(
    session: &mut Session,
    user_id: UserId,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = ProfileRequest::RemoveAvatar { user_id };
    session.ask(ClientMessage::Profile(request)).await
}

/// The picture `avatar_changed` gives `user`, if `message` is one for them.
pub fn changed_for(message: &ServerMessage, user: UserId) -> Option<Option<AvatarId>> {
    match message {
        ServerMessage::Profile(ProfileEvent::AvatarChanged { user_id, avatar })
            if *user_id == user =>
        {
            Some(avatar.clone())
        }
        _ => None,
    }
}

/// The `avatar_changed` of `user` among `before`, or the next one.
pub async fn next_change(
    session: &mut Session,
    before: &[ServerMessage],
    user: UserId,
) -> Option<AvatarId> {
    if let Some(found) = before.iter().find_map(|m| changed_for(m, user)) {
        return found;
    }
    let message = session.wait_for(|m| changed_for(m, user).is_some()).await;
    changed_for(&message, user).expect("avatar_changed")
}

/// Sends `bytes` and makes them the picture of `session`; its identifier.
pub async fn give(session: &mut Session, server: SocketAddr, bytes: &[u8]) -> AvatarId {
    let upload = send(session, server, bytes).await;
    let (answer, before) = set(session, upload).await;
    assert_eq!(answer, Ok(()));
    let user = session.user_id;
    next_change(session, &before, user)
        .await
        .expect("a new picture")
}

/// `GET /avatars/<id>` with `token`.
pub async fn download(server: SocketAddr, token: Option<&FileToken>, id: &AvatarId) -> Response {
    get(server, token, &format!("/avatars/{}", id.as_str())).await
}

/// Is `message` the `profile_moderated` of a removed picture?
pub fn told_removed(message: &ServerMessage) -> bool {
    let action = ProfileModeration::AvatarRemoved;
    *message == ServerMessage::Profile(ProfileEvent::ProfileModerated { action })
}

/// Switches the pictures off in the configuration, as `admin`, and waits
/// until `admin` hears it.
pub async fn switch_pictures_off(admin: &mut Session) {
    let (answer, before) = admin
        .ask(ClientMessage::Config(ConfigRequest::GetConfig))
        .await;
    answer.unwrap();
    let is_config =
        |m: &ServerMessage| matches!(m, ServerMessage::Config(ConfigEvent::Config { .. }));
    let config = match before.into_iter().find(is_config) {
        Some(found) => found,
        None => admin.wait_for(is_config).await,
    };
    let ServerMessage::Config(ConfigEvent::Config { toml, revision }) = config else {
        unreachable!()
    };
    let edited = toml.as_str().replace("photos = true", "photos = false");
    assert_ne!(edited, toml.as_str());
    let apply = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: ConfigText::new(edited).unwrap(),
        base_revision: revision,
        deletions: DeletionPolicy::Refuse,
    });
    admin.ask(apply).await.0.unwrap();
    admin
        .wait_for(|m| {
            matches!(
                m,
                ServerMessage::Profile(ProfileEvent::ProfileFeaturesChanged { features })
                    if features.photos == FeatureState::Disabled
            )
        })
        .await;
}

/// `PUT` of a picture whose body leaves in two writes, `split` bytes then
/// the rest, a pause between them: the signature arrives in two pieces.
pub async fn put_in_two(
    server: SocketAddr,
    token: &FileToken,
    upload: UploadId,
    (body, split): (&[u8], usize),
) -> Response {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let head = format!(
        "PUT /uploads/{upload} HTTP/1.1\r\nHost: test\r\n{}Content-Length: {}\r\n\
         Connection: close\r\n\r\n",
        bearer(Some(token)),
        body.len()
    );
    let mut stream = tls(server).await;
    stream.write_all(head.as_bytes()).await.unwrap();
    stream.write_all(&body[..split]).await.unwrap();
    stream.flush().await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    stream.write_all(&body[split..]).await.unwrap();
    stream.flush().await.unwrap();
    let mut received = Vec::new();
    stream.read_to_end(&mut received).await.unwrap();
    let status = String::from_utf8_lossy(&received)
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .unwrap_or(0);
    Response {
        status,
        head: String::new(),
        body: Vec::new(),
    }
}
