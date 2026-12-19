//! Protocol 9 (T119), against a real server: a version 8 client is
//! refused, `welcome`, `profile` and `storage` carry the neutral values of
//! the new fields, and every new request answers `invalid_state` until the
//! task that serves it (T120 to T128).

mod avatar_common;
mod common;
mod files_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    BeginUpload, BlockedIds, ChannelId, CleanupAction, CleanupTarget, ClientMessage,
    ConversationCursor, ConversationName, Days, DirectAvailability, DirectPolicy, DirectRequest,
    DirectStorage, ErrorCode, FileRequest, GroupInvitees, MemberQuery, PROTOCOL_VERSION,
    ProfileEvent, ProfileRequest, RequestId, ServerFeatures, ServerMessage, Timestamp, UploadId,
    UploadTarget, UserId,
};
use files_common::Session;
use raw_common::{Raw, Received};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// A client speaking version 8 (0.7.0) receives `unsupported_version` with
/// version 9, then the connection closes.
#[tokio::test]
async fn version_eight_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 8).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version: 9 });
    assert_eq!(PROTOCOL_VERSION, 9);
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// `welcome` gives no picture, every feature enabled, no peer, the policy
/// `everyone` and no blocked member.
#[tokio::test]
async fn welcome_carries_the_defaults() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "alice", PROTOCOL_VERSION)
        .await;
    let Received::Message(message) = raw.receive().await else {
        panic!("welcome expected, connection closed");
    };
    let ServerMessage::Welcome(welcome) = *message else {
        panic!("welcome expected, got {message:?}");
    };
    assert_eq!(welcome.direct_policy, DirectPolicy::Everyone);
    assert_eq!(welcome.blocked, BlockedIds::default());
    assert_eq!(welcome.server.photo, None);
    assert_eq!(welcome.server.features, ServerFeatures::default());
    assert!(welcome.server.direct_peers.as_slice().is_empty());
    server.shutdown().await;
}

/// The profile of a member says a direct message is possible.
#[tokio::test]
async fn profiles_say_available() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(GENERAL), data.path()).await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    for user_id in [bob.user_id, alice.user_id] {
        let request = ClientMessage::Profile(ProfileRequest::FetchProfile { user_id });
        assert_eq!(alice.ask(request).await.0, Ok(()));
        let answer = alice
            .wait_for(|m| matches!(m, ServerMessage::Profile(ProfileEvent::Profile { .. })))
            .await;
        let ServerMessage::Profile(ProfileEvent::Profile { profile, .. }) = answer else {
            unreachable!()
        };
        assert_eq!(profile.direct, DirectAvailability::Available);
    }
    server.shutdown().await;
}

/// Every request of protocol 9, on existing targets.
fn direct_requests(member: UserId, place: ChannelId) -> Vec<DirectRequest> {
    vec![
        DirectRequest::OpenDirect { user_id: member },
        DirectRequest::CreateGroup {
            user_ids: GroupInvitees::new(vec![member, UserId::new(99).unwrap()]).unwrap(),
            name: Some(ConversationName::new("Raid").unwrap()),
        },
        DirectRequest::AddParticipant {
            channel_id: place,
            user_id: member,
        },
        DirectRequest::RemoveParticipant {
            channel_id: place,
            user_id: member,
        },
        DirectRequest::RenameConversation {
            channel_id: place,
            name: None,
        },
        DirectRequest::LeaveConversation { channel_id: place },
        DirectRequest::HideConversation { channel_id: place },
        DirectRequest::FetchConversations {
            before: Some(ConversationCursor {
                activity_at: Timestamp(1),
                channel_id: place,
            }),
        },
        DirectRequest::Typing { channel_id: place },
        DirectRequest::BlockUser { user_id: member },
        DirectRequest::UnblockUser { user_id: member },
        DirectRequest::FetchBlocked,
        DirectRequest::SetDirectPolicy {
            policy: DirectPolicy::Nobody,
        },
        DirectRequest::SearchMembers {
            query: MemberQuery::new("bo").unwrap(),
        },
        DirectRequest::SetServerPhoto {
            upload_id: UploadId::new(1).unwrap(),
        },
        DirectRequest::RemoveServerPhoto,
    ]
}

/// Not served yet: `invalid_state` for a member and for an admin, and the
/// session stays open.
#[tokio::test]
async fn new_requests_answer_invalid_state() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let bob = Session::open(server.local_addr(), &Client::new(), "bob").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let general = alice.channel("général");
    for session in [&mut alice, &mut root] {
        for request in direct_requests(bob.user_id, general) {
            let (result, _) = session.ask(ClientMessage::Direct(request.clone())).await;
            assert_eq!(result, Err(ErrorCode::InvalidState), "{request:?}");
        }
    }
    let after = alice.ask(ClientMessage::Profile(ProfileRequest::FetchProfile {
        user_id: bob.user_id,
    }));
    assert_eq!(after.await.0, Ok(()));
    server.shutdown().await;
}

/// The picture of the server cannot be uploaded yet; the profile picture
/// still can.
#[tokio::test]
async fn server_photo_upload_answers_invalid_state() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let spec = avatar_common::announced(1_000);
    for (target, expected) in [
        (UploadTarget::ServerPhoto, Err(ErrorCode::InvalidState)),
        (UploadTarget::Avatar, Ok(())),
    ] {
        let request = BeginUpload::new(target, spec.clone()).unwrap();
        let message = ClientMessage::Files(FileRequest::BeginUpload(request));
        assert_eq!(root.ask(message).await.0, expected, "{target:?}");
    }
    server.shutdown().await;
}

/// The cleanup of the direct messages answers `invalid_state` to an admin
/// and `forbidden` to a member; `storage` counts nothing for them.
#[tokio::test]
async fn direct_messages_cleanup_and_storage() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let mut alice = Session::open(server.local_addr(), &Client::new(), "alice").await;
    let days = Days::new(30).unwrap();
    let target = CleanupTarget::DirectMessagesOlderThan { days };
    let action = CleanupAction::DirectMessagesOlderThan { days };
    assert_eq!(
        storage_common::plan(&mut root, target).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        storage_common::apply(&mut root, action).await,
        Err(ErrorCode::InvalidState)
    );
    assert_eq!(
        storage_common::plan(&mut alice, target).await,
        Err(ErrorCode::Forbidden)
    );
    let report = storage_common::fetch(&mut root).await.unwrap();
    assert_eq!(report.server_photo_bytes, 0);
    let empty = DirectStorage {
        conversations: 0,
        messages: 0,
        files: 0,
        bytes: 0,
    };
    assert_eq!(report.direct_messages, empty);
    server.shutdown().await;
}
