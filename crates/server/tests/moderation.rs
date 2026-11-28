//! Modération et administration (F40 côté serveur, F41, tableau des rôles) :
//! expulsion, bannissement par identité, rôles, nom et mot de passe.

mod common;
mod support;

use std::sync::Arc;

use common::{Client, config_with_admin, start_server, start_server_with_clock};
use disvoice_client_core::{ConnectError, Identity, ImportMode};
use disvoice_protocol::{
    BanDuration, BanExpiry, BanSeconds, CategoryName, DisconnectReason, ErrorCode, Role,
    ServerAccess, ServerMessage, ServerName, ServerPassword, Timestamp, UserId,
};
use disvoice_server::ManualClock;
use support::{rejection, wait_for};

fn refused(result: Result<disvoice_client_core::Connection, ConnectError>) -> ErrorCode {
    match result {
        Err(ConnectError::Rejected(code)) => code,
        Err(other) => panic!("refus attendu, reçu {other:?}"),
        Ok(_) => panic!("refus attendu, connexion acceptée"),
    }
}

/// Une expulsion déconnecte la cible, prévient les autres ; la cible peut
/// revenir. Hors ligne : `not_found` ; soi-même : `invalid_state`.
#[tokio::test]
async fn kicked_user_is_disconnected_and_may_return() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let target = Client::new();
    let mut victim = target
        .connect(server.local_addr(), "cible", None)
        .await
        .unwrap();
    let victim_id = victim.welcome().user_id;

    chief.kick(victim_id).await.unwrap();
    let reason = DisconnectReason::Kicked;
    assert_eq!(
        victim.next_message().await.unwrap(),
        ServerMessage::Disconnected { reason }
    );
    let gone = ServerMessage::UserDisconnected { user_id: victim_id };
    wait_for(&mut chief, |m| *m == gone).await;
    assert_eq!(rejection(chief.kick(victim_id).await), ErrorCode::NotFound);
    let own = chief.welcome().user_id;
    assert_eq!(rejection(chief.kick(own).await), ErrorCode::InvalidState);
    assert!(
        target
            .connect(server.local_addr(), "cible", None)
            .await
            .is_ok()
    );
    server.shutdown().await;
}

/// F41 : le bannissement vise l'identité. Il survit à un changement de
/// pseudo et à l'import de l'identité sur une autre machine ; une autre
/// identité depuis la même adresse IP reste acceptée.
#[tokio::test]
async fn permanent_ban_follows_the_identity() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let target = Client::new();
    let mut victim = target
        .connect(server.local_addr(), "cible", None)
        .await
        .unwrap();

    chief
        .ban(victim.welcome().user_id, BanDuration::Permanent)
        .await
        .unwrap();
    let expiry = BanExpiry::Permanent;
    assert_eq!(
        victim.next_message().await.unwrap(),
        ServerMessage::Disconnected {
            reason: DisconnectReason::Banned { expiry }
        }
    );
    let banned = ErrorCode::Banned { expiry };
    let renamed = target
        .connect(server.local_addr(), "autre-pseudo", None)
        .await;
    assert_eq!(refused(renamed), banned);

    let backup = target.dir.path().join("sauvegarde.json");
    target.identity.export_to(&backup).unwrap();
    let mut elsewhere = Client::new();
    elsewhere.identity =
        Identity::import(&backup, elsewhere.dir.path(), ImportMode::Replace).unwrap();
    let imported = elsewhere.connect(server.local_addr(), "cible", None).await;
    assert_eq!(refused(imported), banned);

    assert!(
        Client::new()
            .connect(server.local_addr(), "voisin", None)
            .await
            .is_ok()
    );
    // Une identité hors ligne peut aussi être bannie ; un inconnu non.
    let unknown = UserId::new(999).unwrap();
    assert_eq!(
        rejection(chief.ban(unknown, BanDuration::Permanent).await),
        ErrorCode::NotFound
    );
    server.shutdown().await;
}

/// F90 : `unban` lève le bannissement d'une identité, qui peut revenir
/// aussitôt ; il est refusé à un membre, et une clé non bannie répond
/// `not_found`.
#[tokio::test]
async fn unban_lets_the_identity_back_and_is_refused_to_members() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let target = Client::new();
    let victim = target
        .connect(server.local_addr(), "cible", None)
        .await
        .unwrap();
    let key = target.identity.public_key();
    chief
        .ban(victim.welcome().user_id, BanDuration::Permanent)
        .await
        .unwrap();
    let refused_while_banned = target.connect(server.local_addr(), "cible", None).await;
    assert!(matches!(
        refused(refused_while_banned),
        ErrorCode::Banned { .. }
    ));

    let mut member = Client::new()
        .connect(server.local_addr(), "membre", None)
        .await
        .unwrap();
    assert_eq!(rejection(member.unban(key).await), ErrorCode::Forbidden);
    let still_banned = target.connect(server.local_addr(), "cible", None).await;
    assert!(matches!(refused(still_banned), ErrorCode::Banned { .. }));

    chief.unban(key).await.unwrap();
    let back = target
        .connect(server.local_addr(), "cible", None)
        .await
        .unwrap();
    assert_eq!(back.welcome().role, Role::Member);
    assert_eq!(rejection(chief.unban(key).await), ErrorCode::NotFound);
    server.shutdown().await;
}

/// F41 : un bannissement à durée expire (horloge manuelle).
#[tokio::test]
async fn temporary_ban_expires() {
    let data = tempfile::tempdir().unwrap();
    let start = Timestamp(1_800_000_000_000);
    let clock = Arc::new(ManualClock::new(start));
    let admin = Client::new();
    let config = config_with_admin(&admin, "");
    let server = start_server_with_clock(config, data.path(), clock.clone()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let target = Client::new();
    let victim = target
        .connect(server.local_addr(), "cible", None)
        .await
        .unwrap();
    let seconds = BanSeconds::new(3600).unwrap();

    chief
        .ban(victim.welcome().user_id, BanDuration::Temporary { seconds })
        .await
        .unwrap();
    let expiry = BanExpiry::Until {
        at: start.plus_seconds(3600),
    };
    let early = target.connect(server.local_addr(), "cible", None).await;
    assert_eq!(refused(early), ErrorCode::Banned { expiry });
    clock.advance_seconds(3599);
    let still = target.connect(server.local_addr(), "cible", None).await;
    assert_eq!(refused(still), ErrorCode::Banned { expiry });
    clock.advance_seconds(1);
    assert!(
        target
            .connect(server.local_addr(), "cible", None)
            .await
            .is_ok()
    );
    server.shutdown().await;
}

/// Promotion et rétrogradation : diffusées, persistées, effectives. Un admin
/// déclaré par le fichier se rétrograde comme les autres ; le dernier admin
/// ne peut pas l'être (`invalid_state`).
#[tokio::test]
async fn roles_are_promoted_demoted_and_persisted() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let chief_id = chief.welcome().user_id;
    let member = Client::new();
    let mut alice = member
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    let alice_id = alice.welcome().user_id;
    let category = || CategoryName::new("Nouvelle").unwrap();

    chief.set_role(alice_id, Role::Admin).await.unwrap();
    let promoted = ServerMessage::RoleChanged {
        user_id: alice_id,
        role: Role::Admin,
    };
    wait_for(&mut alice, |m| *m == promoted).await;
    alice.create_category(category()).await.unwrap();
    alice.close().await.unwrap();
    let mut alice = member
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();
    assert_eq!(alice.welcome().role, Role::Admin);

    // Le fichier n'impose plus rien : le chef rétrogradé devient membre.
    alice.set_role(chief_id, Role::Member).await.unwrap();
    let chief_demoted = ServerMessage::RoleChanged {
        user_id: chief_id,
        role: Role::Member,
    };
    wait_for(&mut chief, |m| *m == chief_demoted).await;
    assert_eq!(
        rejection(chief.create_category(category()).await),
        ErrorCode::Forbidden
    );
    // Dernier admin : il ne peut pas être rétrogradé.
    assert_eq!(
        rejection(alice.set_role(alice_id, Role::Member).await),
        ErrorCode::InvalidState
    );
    alice.create_category(category()).await.unwrap();
    alice.set_role(chief_id, Role::Admin).await.unwrap();
    let chief_promoted = ServerMessage::RoleChanged {
        user_id: chief_id,
        role: Role::Admin,
    };
    wait_for(&mut chief, |m| *m == chief_promoted).await;
    chief.create_category(category()).await.unwrap();

    chief.set_role(alice_id, Role::Member).await.unwrap();
    let demoted = ServerMessage::RoleChanged {
        user_id: alice_id,
        role: Role::Member,
    };
    wait_for(&mut alice, |m| *m == demoted).await;
    assert_eq!(
        rejection(alice.create_category(category()).await),
        ErrorCode::Forbidden
    );
    let unknown = UserId::new(999).unwrap();
    assert_eq!(
        rejection(chief.set_role(unknown, Role::Admin).await),
        ErrorCode::NotFound
    );
    server.shutdown().await;
}

/// Nom et mot de passe du serveur : diffusés et persistés ; les sessions
/// ouvertes restent connectées, les nouvelles doivent fournir le mot de passe.
#[tokio::test]
async fn server_name_and_password_are_changed_by_admins() {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(server.local_addr(), "chef", None)
        .await
        .unwrap();
    let member = Client::new();
    let mut alice = member
        .connect(server.local_addr(), "alice", None)
        .await
        .unwrap();

    let name = ServerName::new("Chez nous").unwrap();
    chief.set_server_name(name.clone()).await.unwrap();
    let renamed = ServerMessage::ServerRenamed { name: name.clone() };
    wait_for(&mut alice, |m| *m == renamed).await;

    let password = ServerPassword::new("sésame").unwrap();
    chief.set_server_password(Some(password)).await.unwrap();
    let protected = ServerMessage::ServerAccessChanged {
        access: ServerAccess::PasswordProtected,
    };
    wait_for(&mut alice, |m| *m == protected).await;
    // La session ouverte d'Alice reste active : elle reçoit une réponse.
    let chief_id = chief.welcome().user_id;
    assert_eq!(rejection(alice.kick(chief_id).await), ErrorCode::Forbidden);
    let without = Client::new()
        .connect(server.local_addr(), "bob", None)
        .await;
    assert_eq!(refused(without), ErrorCode::PasswordRequired);
    let with = Client::new()
        .connect(server.local_addr(), "bob", Some("sésame"))
        .await
        .unwrap();
    assert_eq!(with.welcome().server.name, name);
    assert_eq!(
        with.welcome().server.access,
        ServerAccess::PasswordProtected
    );
    alice.close().await.unwrap();
    chief.close().await.unwrap();
    server.shutdown().await;

    let restarted = start_server(config_with_admin(&admin, ""), data.path()).await;
    let mut chief = admin
        .connect(restarted.local_addr(), "chef", Some("sésame"))
        .await
        .unwrap();
    assert_eq!(chief.welcome().server.name, name);
    chief.set_server_password(None).await.unwrap();
    let public = member
        .connect(restarted.local_addr(), "alice", None)
        .await
        .unwrap();
    assert_eq!(public.welcome().server.access, ServerAccess::Public);
    restarted.shutdown().await;
}
