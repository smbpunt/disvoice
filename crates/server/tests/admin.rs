//! Rôles d'admin : jeton du premier démarrage (F42), admins du fichier de
//! configuration (F50). Les droits de chaque action : `roles.rs`.

mod common;

use common::{Client, config, config_with_admin, start_server};
use disvoice_client_core::ConnectionError;
use disvoice_protocol::{ErrorCode, Role, ServerMessage};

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
    // F75 : Alice reçoit l'état complet vu par un admin.
    let refreshed = tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let ServerMessage::ViewRefreshed { server } =
                alice_connection.next_message().await.unwrap()
            {
                return server;
            }
        }
    })
    .await
    .expect("view_refreshed après le jeton");
    let me = refreshed.users.iter().find(|user| user.user_id == alice_id);
    assert_eq!(me.map(|user| user.role), Some(Role::Admin));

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
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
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
