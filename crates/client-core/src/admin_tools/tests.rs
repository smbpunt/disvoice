//! Moteur d'outils sur le faux lien : ce qui part au serveur, et le texte
//! rendu au LLM pour chaque réponse ou refus.

use disvoice_protocol::{
    BanDuration, BanSeconds, ChangeAction, ChangeSummary, ConfigChange, ConfigRevision,
    DeletionPolicy, ErrorCode, UserId,
};
use serde_json::{Value, json};

use super::fake::{FakeLink, Sent, key};
use super::{LinkError, ToolReply, call_tool};
use crate::servers::{ConnectionStatus, StopReason};

const REVISION: &str = "0707070707070707070707070707070707070707070707070707070707070707";

fn change(action: ChangeAction, summary: &str) -> ConfigChange {
    ConfigChange {
        action,
        summary: ChangeSummary::new(summary).unwrap(),
    }
}

fn toml_arguments(allow_deletions: Option<bool>) -> Value {
    let mut arguments = json!({ "toml": "config_version = 2\n", "base_revision": REVISION });
    if let Some(allow) = allow_deletions {
        arguments["allow_deletions"] = json!(allow);
    }
    arguments
}

async fn run(link: &mut FakeLink, name: &str, arguments: Value) -> ToolReply {
    call_tool(link, name, arguments).await
}

/// F87 : le TOML du serveur est rendu tel quel, avec sa révision.
#[tokio::test]
async fn read_config_renders_toml_and_revision() {
    let mut link = FakeLink::new();
    let reply = run(&mut link, "read_config", json!({})).await;
    assert!(!reply.is_refused());
    assert!(reply.text().contains(REVISION));
    assert!(
        reply
            .text()
            .ends_with("config_version = 2\nname = \"Test\"\n")
    );
    assert_eq!(link.sent, [Sent::GetConfig]);
}

/// F88 : le plan du serveur est dit en clair ; une suppression annonce
/// qu'il faudra `allow_deletions`.
#[tokio::test]
async fn plan_is_told_in_clear_words() {
    let mut link = FakeLink::new();
    link.changes = vec![
        change(ChangeAction::Create, "crée #jeux"),
        change(
            ChangeAction::Delete,
            "supprime #général et ses 340 messages",
        ),
    ];
    let reply = run(&mut link, "plan_config", toml_arguments(None)).await;
    let text = reply.text();
    assert!(text.contains("- [création] crée #jeux"));
    assert!(text.contains("- [suppression] supprime #général et ses 340 messages"));
    assert!(text.contains("allow_deletions"));
    let Sent::Plan(_, base) = &link.sent[0] else {
        panic!("plan attendu : {:?}", link.sent);
    };
    assert_eq!(*base, ConfigRevision::from_bytes([7; 32]));

    link.changes.clear();
    let reply = run(&mut link, "plan_config", toml_arguments(None)).await;
    assert!(reply.text().starts_with("Aucun changement"));
}

/// F89 : sans `allow_deletions`, les suppressions sont refusées ; le refus
/// du serveur est relayé avec la marche à suivre.
#[tokio::test]
async fn deletions_need_explicit_permission() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::DeletionsNotAllowed));
    let reply = run(&mut link, "apply_config", toml_arguments(None)).await;
    assert!(reply.is_refused());
    assert!(reply.text().contains("allow_deletions à true"));
    assert!(reply.text().contains("Rien n'a été appliqué"));
    let deletions = |sent: &Sent| match sent {
        Sent::Apply(_, _, deletions) => *deletions,
        other => panic!("application attendue : {other:?}"),
    };
    assert_eq!(deletions(&link.sent[0]), DeletionPolicy::Refuse);

    link.refusal = None;
    link.changes = vec![change(ChangeAction::Delete, "supprime #général")];
    let reply = run(&mut link, "apply_config", toml_arguments(Some(true))).await;
    assert!(reply.text().starts_with("Configuration appliquée"));
    assert!(reply.text().contains(&"08".repeat(32)));
    assert_eq!(deletions(&link.sent[1]), DeletionPolicy::Allow);
}

/// F89 : une révision périmée est refusée ; il faut relire.
#[tokio::test]
async fn stale_revision_asks_to_read_again() {
    let mut link = FakeLink::new();
    let current = ConfigRevision::from_bytes([9; 32]);
    link.refusal = Some(LinkError::Rejected(ErrorCode::ConfigConflict {
        revision: current,
    }));
    let reply = run(&mut link, "apply_config", toml_arguments(Some(true))).await;
    assert!(reply.is_refused());
    assert!(reply.text().contains(&current.to_hex()));
    assert!(reply.text().contains("Relire avec read_config"));
}

/// F85 : une identité non admin est refusée par le serveur, et le refus
/// dit quelle clé déclarer admin.
#[tokio::test]
async fn non_admin_refusal_names_the_key_to_declare() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::Forbidden));
    let reply = run(&mut link, "read_config", Value::Null).await;
    assert!(reply.is_refused());
    assert!(reply.text().contains("n'est pas admin"));
    assert!(reply.text().contains(&format!("admins = [\"{}\"]", key())));
}

/// F90 : les connectés, avec leur identifiant et cette session marquée.
#[tokio::test]
async fn users_are_listed() {
    let mut link = FakeLink::new();
    let reply = run(&mut link, "list_users", json!({})).await;
    let text = reply.text();
    assert!(text.starts_with("2 utilisateur(s)"));
    assert!(text.contains("- user_id 1 : alice (admin)"));
    assert!(text.contains("- user_id 2 : mcp (admin, cette session)"));
}

/// F90 : expulser, bannir et débannir envoient la bonne requête.
#[tokio::test]
async fn moderation_requests_are_sent() {
    let mut link = FakeLink::new();
    let target = UserId::new(5).unwrap();
    let reply = run(&mut link, "kick", json!({ "user_id": 5 })).await;
    assert!(reply.text().contains("expulsé"));
    run(&mut link, "ban", json!({ "user_id": 5 })).await;
    let reply = run(
        &mut link,
        "ban",
        json!({ "user_id": 5, "duration_seconds": 600 }),
    )
    .await;
    assert!(reply.text().contains("600 s"));
    let hex = key().to_hex();
    let reply = run(&mut link, "unban", json!({ "public_key": hex })).await;
    assert!(reply.text().contains(&hex));
    let ten_minutes = BanDuration::Temporary {
        seconds: BanSeconds::new(600).unwrap(),
    };
    assert_eq!(
        link.sent,
        [
            Sent::Kick(target),
            Sent::Ban(target, BanDuration::Permanent),
            Sent::Ban(target, ten_minutes),
            Sent::Unban(key()),
        ]
    );
}

/// Un refus `not_found` dit ce qui manque selon l'outil.
#[tokio::test]
async fn not_found_depends_on_the_tool() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::NotFound));
    let kick = run(&mut link, "kick", json!({ "user_id": 9 })).await;
    assert!(kick.text().contains("pas connecté"));
    let unban = run(&mut link, "unban", json!({ "public_key": key().to_hex() })).await;
    assert!(unban.text().contains("pas bannie"));
}

/// Un appel invalide n'atteint pas le serveur.
#[tokio::test]
async fn invalid_calls_send_nothing() {
    let mut link = FakeLink::new();
    let unknown = run(&mut link, "drop_database", json!({})).await;
    assert!(unknown.is_refused());
    assert!(unknown.text().contains("read_config"));
    let missing = run(&mut link, "apply_config", json!({ "toml": "x" })).await;
    assert!(missing.text().contains("base_revision"));
    assert!(link.sent.is_empty());
}

/// Sans connexion, la raison est expliquée.
#[tokio::test]
async fn lost_connection_is_explained() {
    let mut link = FakeLink::new();
    let stopped = ConnectionStatus::Stopped(StopReason::Refused(ErrorCode::PasswordRequired));
    link.refusal = Some(LinkError::Unavailable(stopped));
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(reply.text().contains("DISVOICE_SERVER_PASSWORD"));
    link.refusal = Some(LinkError::Interrupted);
    let reply = run(&mut link, "kick", json!({ "user_id": 3 })).await;
    assert!(reply.text().contains("a pu être faite ou non"));
}

/// F189 : les outils d'administration (MCP, bot) parlent français, même
/// quand l'interface du client est en anglais : ils ne passent pas par les
/// catalogues de l'interface.
#[cfg(feature = "share")]
#[tokio::test]
async fn tools_stay_in_french_when_the_client_is_in_english() {
    use crate::i18n::{ConnectionText, Lang};
    use crate::servers::RetryCause;

    let cause = RetryCause::ServerFull;
    assert_eq!(ConnectionText::Retry(cause).text(Lang::En), "server full");
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Unavailable(ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::from_secs(1),
        cause,
    }));
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(reply.text().contains("serveur plein"), "{}", reply.text());
    assert!(!reply.text().contains("server full"));
}
