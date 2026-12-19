//! Tools for the tests of the picture of the server (T128): send it as a
//! client does (`begin_upload` for `server_photo`, `PUT`,
//! `set_server_photo`), remove it, hear of it, and switch it in the file.

#![allow(dead_code)]

use std::net::SocketAddr;

use disvoice_protocol::{
    AvatarId, BeginUpload, ChangeAction, ClientMessage, DirectEvent, DirectRequest, ErrorCode,
    FileRequest, ServerFeatures, ServerMessage, UploadId, UploadTarget,
};

use crate::avatar_common::announced;
use crate::blocking_common::apply_edited;
use crate::files_common::{Session, put};

/// `begin_upload` of a picture of the server of `size` bytes;
/// `upload_ready` follows the `ack`.
pub async fn begin(session: &mut Session, size: usize) -> Result<UploadId, ErrorCode> {
    let begin = BeginUpload::new(UploadTarget::ServerPhoto, announced(size)).unwrap();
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

/// Reserves then sends `bytes` as the picture of the server; the upload.
pub async fn send(session: &mut Session, server: SocketAddr, bytes: &[u8]) -> UploadId {
    let upload = begin(session, bytes.len()).await.unwrap();
    let path = format!("/uploads/{upload}");
    let sent = put(server, Some(&session.token), &path, bytes).await;
    assert_eq!(sent.status, 204, "picture received");
    upload
}

/// `set_server_photo`; the answer and the messages received before it.
pub async fn set(
    session: &mut Session,
    upload_id: UploadId,
) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = DirectRequest::SetServerPhoto { upload_id };
    session.ask(ClientMessage::Direct(request)).await
}

/// `remove_server_photo`; the answer and the messages received before it.
pub async fn remove(session: &mut Session) -> (Result<(), ErrorCode>, Vec<ServerMessage>) {
    let request = DirectRequest::RemoveServerPhoto;
    session.ask(ClientMessage::Direct(request)).await
}

/// The picture `server_photo_changed` gives, if `message` is one.
pub fn changed(message: &ServerMessage) -> Option<Option<AvatarId>> {
    match message {
        ServerMessage::Direct(DirectEvent::ServerPhotoChanged { photo }) => Some(photo.clone()),
        _ => None,
    }
}

/// The first `server_photo_changed` among `before`, or the next one.
pub async fn next_change(session: &mut Session, before: &[ServerMessage]) -> Option<AvatarId> {
    if let Some(found) = before.iter().find_map(changed) {
        return found;
    }
    let message = session.wait_for(|m| changed(m).is_some()).await;
    changed(&message).expect("server_photo_changed")
}

/// The features `server_features_changed` gives, if `message` is one.
pub fn features(message: &ServerMessage) -> Option<ServerFeatures> {
    match message {
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }) => Some(*features),
        _ => None,
    }
}

/// Sends `bytes` and makes them the picture of the server, as `admin`; its
/// identifier, as `admin` hears it.
pub async fn give(admin: &mut Session, server: SocketAddr, bytes: &[u8]) -> AvatarId {
    let upload = send(admin, server, bytes).await;
    let (answer, before) = set(admin, upload).await;
    assert_eq!(answer, Ok(()));
    next_change(admin, &before).await.expect("a new picture")
}

/// Sets `server_photo` of the file to `enabled`, as `admin`; the actions of
/// the changes applied.
pub async fn switch(admin: &mut Session, enabled: bool) -> Vec<ChangeAction> {
    let (from, to) = if enabled {
        ("server_photo = false", "server_photo = true")
    } else {
        ("server_photo = true", "server_photo = false")
    };
    apply_edited(admin, |toml| toml.replacen(from, to, 1)).await
}
