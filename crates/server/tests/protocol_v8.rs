//! Protocol 8 (T101), against a real server: a version 7 client is
//! refused, `welcome` and the messages carry the default values of the new
//! fields, and every new request answers `invalid_state` until its task
//! (T102, T106, T108) serves it.

mod common;
mod files_common;
mod raw_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    AvatarFormat, AvatarPixels, BeginUpload, ClientFrame, ClientMessage, ErrorCode, FeatureState,
    FileName, FileRequest, FileSize, LinkHandle, LinkSite, Nickname, PROTOCOL_VERSION,
    ProfileFeatures, ProfileLink, ProfileLinks, ProfileRequest, RequestId, ServerMessage, Status,
    UploadContent, UploadId, UploadSpec, UploadTarget,
};
use files_common::Session;
use raw_common::{Raw, Received};
use tokio_tungstenite::tungstenite::Message;

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// `auth` frame of a version 7 client (0.6.0): no `status`.
fn version_seven_auth(raw: &Raw) -> String {
    let identity = Client::new().identity;
    let frame = ClientFrame {
        request_id: RequestId(1),
        message: ClientMessage::Auth {
            protocol_version: 7,
            public_key: identity.public_key(),
            nickname: Nickname::new("ancien").unwrap(),
            password: None,
            signature: identity.sign_challenge(&raw.challenge),
            status: Status::Online,
        },
    };
    let mut json = serde_json::to_value(&frame).unwrap();
    json.as_object_mut().unwrap().remove("status");
    json.to_string()
}

/// A client speaking version 7 (0.6.0), whose `auth` has no `status`,
/// receives `unsupported_version` with version 8, then the connection
/// closes.
#[tokio::test]
async fn version_seven_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    let frame = version_seven_auth(&raw);
    raw.send_raw(Message::text(frame)).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 8 });
    assert_eq!(PROTOCOL_VERSION, 8);
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// Sends the `auth` of a version 7 client on a new connection; the error.
async fn refuse_version_seven(server: std::net::SocketAddr) -> ErrorCode {
    let mut raw = Raw::open(server).await;
    let frame = version_seven_auth(&raw);
    raw.send_raw(Message::text(frame)).await;
    let ServerMessage::Error { error, .. } = raw.error().await else {
        unreachable!()
    };
    error
}

/// An `auth` of version 7, unreadable in version 8, counts as a failure for
/// the per-IP limit, like `malformed_message` before. A connection that got
/// its `hello` before the address was blocked, then sends such an `auth`,
/// gets `too_many_attempts`, not `unsupported_version`.
#[tokio::test]
async fn version_seven_auth_counts_and_is_blocked() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut waiting = Raw::open(server.local_addr()).await;
    let unsupported = ErrorCode::UnsupportedVersion { server_version: 8 };
    for _ in 0..5 {
        assert_eq!(refuse_version_seven(server.local_addr()).await, unsupported);
    }
    let frame = version_seven_auth(&waiting);
    waiting.send_raw(Message::text(frame)).await;
    let ServerMessage::Error { request_id, error } = waiting.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert!(
        matches!(error, ErrorCode::TooManyAttempts { .. }),
        "{error:?}"
    );
    server.shutdown().await;
}

/// `welcome` gives the nickname, one member, every part of the profile
/// enabled, and every user `online` without picture.
#[tokio::test]
async fn welcome_carries_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    assert_eq!(bob.server.member_count.get(), 1);
    assert_eq!(bob.server.profile_features, ProfileFeatures::default());
    assert_eq!(bob.server.profile_features.photos, FeatureState::Enabled);
    assert_eq!(bob.server.users.len(), 2);
    for user in &bob.server.users {
        assert_eq!(user.status, Status::Online);
        assert_eq!(user.avatar, None);
    }
    let me = bob
        .server
        .users
        .iter()
        .find(|user| user.user_id == bob.user_id);
    assert_eq!(me.map(|user| user.nickname.as_str()), Some("bob"));
    drop(alice);
    server.shutdown().await;
}

/// A message carries no picture and no span yet.
#[tokio::test]
async fn messages_carry_no_picture_nor_span() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let _bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let general = alice.channel("général");
    let message = alice.send(general, Some("salut @bob"), &[]).await.unwrap();
    assert_eq!(message.author_avatar, None);
    assert!(message.content.mention_spans().is_empty());
    server.shutdown().await;
}

fn link() -> ProfileLink {
    ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new("alice").unwrap(),
    }
}

/// Every request of protocol 8 answers `invalid_state`, for a member as
/// for an admin, and a picture upload as well.
#[tokio::test]
async fn new_requests_answer_invalid_state() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let mut bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let target = bob.user_id;
    let requests = [
        ProfileRequest::SetNickname {
            user_id: target,
            nickname: Nickname::new("robert").unwrap(),
        },
        ProfileRequest::SetStatus {
            status: Status::Away,
        },
        ProfileRequest::SetTagline { tagline: None },
        ProfileRequest::SetLinks {
            links: ProfileLinks::new(vec![link()]).unwrap(),
        },
        ProfileRequest::ClearTagline { user_id: target },
        ProfileRequest::RemoveLink {
            user_id: target,
            link: link(),
        },
        ProfileRequest::SetAvatar {
            upload_id: UploadId::new(1).unwrap(),
        },
        ProfileRequest::RemoveAvatar { user_id: target },
        ProfileRequest::FetchProfile { user_id: target },
    ];
    for request in requests {
        for session in [&mut alice, &mut bob] {
            let message = ClientMessage::Profile(request.clone());
            let (answer, _) = session.ask(message).await;
            assert_eq!(answer, Err(ErrorCode::InvalidState), "{request:?}");
        }
    }
    let picture = UploadSpec {
        name: FileName::new("moi.png").unwrap(),
        size: FileSize::new(1000).unwrap(),
        content: UploadContent::Avatar {
            format: AvatarFormat::Png,
            side: AvatarPixels::new(256).unwrap(),
        },
    };
    let begin = BeginUpload::new(UploadTarget::Avatar, picture).unwrap();
    let message = ClientMessage::Files(FileRequest::BeginUpload(begin));
    let (answer, _) = bob.ask(message).await;
    assert_eq!(answer, Err(ErrorCode::InvalidState));
    server.shutdown().await;
}

/// `storage` gives the weight of the pictures: none yet.
#[tokio::test]
async fn storage_counts_no_picture_yet() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut alice = Session::open(server.local_addr(), &admin, "alice").await;
    let (answer, _) = alice
        .ask(ClientMessage::Files(FileRequest::FetchStorage))
        .await;
    assert_eq!(answer, Ok(()));
    let report = alice
        .wait_for(|message| matches!(message, ServerMessage::Storage(_)))
        .await;
    let ServerMessage::Storage(report) = report else {
        unreachable!()
    };
    assert_eq!(report.avatars_bytes, 0);
    server.shutdown().await;
}
