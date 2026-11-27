//! Rôles d'admin : jeton du premier démarrage (F42), admins du fichier de
//! configuration (F50), droits sur les messages pas encore pris en charge.

mod common;

use common::{Client, config, start_server};
use disvoice_client_core::ConnectionError;
use disvoice_protocol::{
    CategoryName, ChannelId, ClientMessage, ErrorCode, MessageBody, Role, ServerMessage,
};

/// F42 : le premier qui saisit le jeton devient admin, le jeton est ensuite
/// invalidé, et le rôle persiste.
#[tokio::test]
async fn first_redeemer_of_admin_token_becomes_admin() {
    let data = tempfile::tempdir().unwrap();
    let server = start_server(config(""), data.path()).await;
    let token = server
        .admin_token()
        .expect("jeton affiché au premier démarrage");
    let alice = Client::new();
    let bob = Client::new();
    let mut alice_connection = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let mut bob_connection = bob.connect(server.local_addr(), "bob", None).await.unwrap();
    let alice_id = alice_connection.welcome().user_id;

    assert_eq!(
        alice_connection.redeem_admin_token(token).await.unwrap(),
        Role::Admin
    );
    let error = bob_connection.redeem_admin_token(token).await.unwrap_err();
    assert!(
        matches!(
            error,
            ConnectionError::Rejected(ErrorCode::InvalidAdminToken)
        ),
        "{error:?}"
    );
    // Bob a été prévenu de la promotion d'Alice.
    let mut saw_promotion = false;
    while let Ok(Ok(message)) = tokio::time::timeout(
        std::time::Duration::from_millis(200),
        bob_connection.next_message(),
    )
    .await
    {
        saw_promotion |= message
            == ServerMessage::RoleChanged {
                user_id: alice_id,
                role: Role::Admin,
            };
    }
    assert!(saw_promotion);

    alice_connection.close().await.unwrap();
    let again = alice
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    assert_eq!(again.welcome().role, Role::Admin);
    server.shutdown().await;

    let restarted = start_server(config(""), data.path()).await;
    assert_eq!(restarted.admin_token(), None);
    restarted.shutdown().await;
}

/// F50 : une clé publique listée dans `admins` est admin dès sa connexion.
#[tokio::test]
async fn configured_admin_key_is_admin() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let extra = format!("admins = [\"{}\"]", admin.identity.public_key().to_hex());
    let server = start_server(config(&extra), data.path()).await;
    let connection = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    assert_eq!(connection.welcome().role, Role::Admin);
    let member = Client::new()
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(member.welcome().role, Role::Member);
    server.shutdown().await;
}

async fn request_error(
    connection: &mut disvoice_client_core::Connection,
    message: ClientMessage,
) -> ErrorCode {
    let request_id = connection.send(message).await.unwrap();
    loop {
        if let ServerMessage::Error {
            request_id: Some(id),
            error,
        } = connection.next_message().await.unwrap()
            && id == request_id
        {
            return error;
        }
    }
}

/// Droits vérifiés à un seul endroit : un membre reçoit `forbidden` pour une
/// action d'admin, et un message pas encore pris en charge répond
/// `not_implemented` proprement.
#[tokio::test]
async fn unimplemented_messages_answer_typed_errors() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let extra = format!("admins = [\"{}\"]", admin.identity.public_key().to_hex());
    let server = start_server(config(&extra), data.path()).await;
    let mut member = Client::new()
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();

    let create = || ClientMessage::CreateCategory {
        name: CategoryName::new("Nouvelle").unwrap(),
    };
    let send = ClientMessage::SendMessage {
        channel_id: ChannelId::new(1).unwrap(),
        body: MessageBody::new("bonjour").unwrap(),
    };
    assert_eq!(
        request_error(&mut member, create()).await,
        ErrorCode::Forbidden
    );
    assert_eq!(
        request_error(&mut chief, create()).await,
        ErrorCode::NotImplemented
    );
    assert_eq!(
        request_error(&mut member, send).await,
        ErrorCode::NotImplemented
    );
    assert_eq!(
        request_error(&mut member, ClientMessage::LeaveVoice).await,
        ErrorCode::NotImplemented
    );
    server.shutdown().await;
}
