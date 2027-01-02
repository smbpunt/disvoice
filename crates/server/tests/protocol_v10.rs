//! Protocol 10 (T141), against a real server: a version 9 client is
//! refused; the feature is announced enabled (T146), nothing is stored
//! before a preview, and the three requests answer by their rights (T148).

mod common;
mod files_common;
mod raw_common;
mod storage_common;
mod support;

use common::{Client, config, config_with_admin, start_server};
use disvoice_protocol::{
    ClientMessage, ErrorCode, FeatureState, LinkPreviewRequest, LinkPreviewSettings, MessageId,
    PROTOCOL_VERSION, PreviewDomain, PreviewDomains, RequestId, ServerMessage,
};
use files_common::Session;
use raw_common::{Raw, Received};

const GENERAL: &str = "[[channels]]\nname = \"général\"\ntype = \"text\"";

/// A client speaking version 9 (0.8.0) receives `unsupported_version` with
/// the version of the server, then the connection closes.
#[tokio::test]
async fn version_nine_clients_are_refused() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let mut raw = Raw::open(server.local_addr()).await;
    raw.auth(&Client::new().identity, "ancien", 9).await;
    let ServerMessage::Error { request_id, error } = raw.error().await else {
        unreachable!()
    };
    assert_eq!(request_id, Some(RequestId(1)));
    let server_version = PROTOCOL_VERSION;
    assert_eq!(error, ErrorCode::UnsupportedVersion { server_version });
    assert!(matches!(raw.receive().await, Received::Closed));
    server.shutdown().await;
}

/// The three requests of version 10, for any message, known or not.
fn requests(message_id: MessageId) -> [ClientMessage; 3] {
    let domains = PreviewDomains::new(vec![PreviewDomain::new("exemple.fr").unwrap()]).unwrap();
    let settings = LinkPreviewSettings {
        state: FeatureState::Enabled,
        allowed_domains: PreviewDomains::default(),
        blocked_domains: domains,
    };
    [
        LinkPreviewRequest::RemoveLinkPreview { message_id },
        LinkPreviewRequest::GetLinkPreviewSettings,
        LinkPreviewRequest::SetLinkPreviewSettings(settings.into()),
    ]
    .map(ClientMessage::LinkPreview)
}

/// The feature is enabled in `welcome`; a message goes out without its
/// preview (F391). Without any preview, a removal by its author is
/// accepted without effect, by another member refused, and for an unknown
/// message `not_found` (F424: no answer tells the state of a load); the
/// settings are for the admin alone.
#[tokio::test]
async fn preview_requests_answer_by_their_rights() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let address = server.local_addr();
    let mut root = Session::open(address, &admin, "root").await;
    let mut alice = Session::open(address, &Client::new(), "alice").await;
    let mut bob = Session::open(address, &Client::new(), "bob").await;
    for session in [&root, &alice, &bob] {
        assert_eq!(session.server.features.link_previews, FeatureState::Enabled);
    }
    let general = alice.channel("général");
    let sent = alice
        .send(general, Some("voir https://exemple.fr/page"), &[])
        .await
        .unwrap();
    assert_eq!(sent.link_preview, None);
    let unknown = MessageId::new(sent.id.get() + 1_000).unwrap();
    let expected = [
        (
            &mut alice,
            [Ok(()), Err(ErrorCode::NotFound), Err(ErrorCode::Forbidden)],
        ),
        (
            &mut bob,
            [
                Err(ErrorCode::Forbidden),
                Err(ErrorCode::NotFound),
                Err(ErrorCode::Forbidden),
            ],
        ),
        (&mut root, [Ok(()), Err(ErrorCode::NotFound), Ok(())]),
    ];
    for (session, [own, missing, settings]) in expected {
        let [remove_sent, get, set] = requests(sent.id);
        let [remove_unknown, _, _] = requests(unknown);
        assert_eq!(session.ask(remove_sent).await.0, own);
        assert_eq!(session.ask(remove_unknown).await.0, missing);
        assert_eq!(session.ask(get).await.0, settings);
        assert_eq!(session.ask(set).await.0, settings);
    }
    server.shutdown().await;
}

/// Without any preview, `storage` counts no preview picture.
#[tokio::test]
async fn storage_counts_no_preview() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, GENERAL), data.path()).await;
    let mut root = Session::open(server.local_addr(), &admin, "root").await;
    let report = storage_common::fetch(&mut root).await.unwrap();
    assert_eq!(report.link_previews_bytes, 0);
    server.shutdown().await;
}
