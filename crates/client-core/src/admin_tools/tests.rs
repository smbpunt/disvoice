//! Tool engine on the fake link: what goes to the server, and the text
//! returned to the LLM for each response or refusal.

use disvoice_protocol::{
    AvatarId, BanDuration, BanSeconds, ChangeAction, ChangeSummary, ConfigChange, ConfigRevision,
    ConfigText, DeletionPolicy, ErrorCode, FeatureState, LinkHandle, LinkSite, MemberCount,
    ProfileLink, ProfileLinks, Status, Tagline, UserId,
};
use serde_json::{Value, json};

use super::fake::{FakeLink, Sent, key};
use super::{ConfigPreview, LinkError, ToolReply, call_tool, preview_config};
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

/// F87: the server's TOML is returned as is, with its revision.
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

/// F88: the server's plan is stated in plain words; a deletion announces
/// that `allow_deletions` will be needed.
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
        panic!("plan expected: {:?}", link.sent);
    };
    assert_eq!(*base, ConfigRevision::from_bytes([7; 32]));

    link.changes.clear();
    let reply = run(&mut link, "plan_config", toml_arguments(None)).await;
    assert!(reply.text().starts_with("Aucun changement"));
}

/// F94: the plan shown to a human lists the changes without the
/// instructions meant for the LLM; an empty plan says so.
#[tokio::test]
async fn config_preview_carries_no_instruction_for_the_llm() {
    let mut link = FakeLink::new();
    link.changes = vec![change(ChangeAction::Delete, "supprime #général")];
    let toml = || ConfigText::new("config_version = 2\n").unwrap();
    let revision = ConfigRevision::from_bytes([7; 32]);
    let preview = preview_config(&mut link, toml(), revision).await.unwrap();
    let ConfigPreview::Changes(text) = preview else {
        panic!("changes expected: {preview:?}");
    };
    assert!(text.contains("- [suppression] supprime #général"), "{text}");
    assert!(!text.contains("allow_deletions"), "{text}");
    link.changes.clear();
    let preview = preview_config(&mut link, toml(), revision).await.unwrap();
    assert!(
        matches!(preview, ConfigPreview::Unchanged(_)),
        "{preview:?}"
    );
}

/// F89: without `allow_deletions`, deletions are refused; the server's
/// refusal is relayed with the steps to follow.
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
        other => panic!("apply expected: {other:?}"),
    };
    assert_eq!(deletions(&link.sent[0]), DeletionPolicy::Refuse);

    link.refusal = None;
    link.changes = vec![change(ChangeAction::Delete, "supprime #général")];
    let reply = run(&mut link, "apply_config", toml_arguments(Some(true))).await;
    assert!(reply.text().starts_with("Configuration appliquée"));
    assert!(reply.text().contains(&"08".repeat(32)));
    assert_eq!(deletions(&link.sent[1]), DeletionPolicy::Allow);
}

/// F89: a stale revision is refused; it must be read again.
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

/// F85: a non-admin identity is refused by the server, and the refusal
/// says which key to declare admin.
#[tokio::test]
async fn non_admin_refusal_names_the_key_to_declare() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::Forbidden));
    let reply = run(&mut link, "read_config", Value::Null).await;
    assert!(reply.is_refused());
    assert!(reply.text().contains("n'est pas admin"));
    assert!(reply.text().contains(&format!("admins = [\"{}\"]", key())));
}

/// F90, F313: connected users, with their identifier, this session marked,
/// and their profile read one after the other, one request per user.
#[tokio::test]
async fn users_are_listed_with_their_profile() {
    let mut link = FakeLink::new();
    let alice = UserId::new(1).unwrap();
    link.profiles[0].tagline = Some(Tagline::new("Toujours « là »\u{200B}").unwrap());
    link.profiles[0].links = ProfileLinks::new(vec![ProfileLink {
        site: LinkSite::Github,
        handle: LinkHandle::new("alice.dev").unwrap(),
    }])
    .unwrap();
    link.profiles[0].avatar = Some(AvatarId::new("photo_1").unwrap());
    link.profiles[0].status = Some(Status::DoNotDisturb);
    link.profiles[0].message_count = MemberCount::new(12).unwrap();
    let reply = run(&mut link, "list_users", json!({})).await;
    let text = reply.text();
    assert!(text.starts_with("2 utilisateur(s)"), "{text}");
    assert!(text.contains("- user_id 1 : « alice » (admin)\n"), "{text}");
    assert!(
        text.contains("  statut : ne pas déranger ; photo : oui ; membre depuis le 27/11/2026 (UTC) ; 12 messages\n"),
        "{text}"
    );
    assert!(
        text.contains("  accroche : « Toujours ‹ là › »\n"),
        "{text}"
    );
    assert!(text.contains("  liens : GitHub « alice.dev »\n"), "{text}");
    assert!(text.contains("- user_id 2 : « mcp » (admin, cette session)\n"));
    assert!(text.contains("photo : non ; membre depuis le 27/11/2026 (UTC) ; 0 message\n"));
    assert!(
        text.contains("  accroche : aucune\n  liens : aucun\n"),
        "{text}"
    );
    let mcp = UserId::new(2).unwrap();
    assert_eq!(
        link.sent,
        [
            Sent::Presence,
            Sent::FetchProfile(alice),
            Sent::FetchProfile(mcp)
        ]
    );
}

/// F286, F313: a user gone or invisible between the list and their
/// profile (status `null`) is not listed.
#[tokio::test]
async fn a_user_no_longer_seen_is_not_listed() {
    let mut link = FakeLink::new();
    link.profiles[0].status = None;
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(
        reply.text().starts_with("1 utilisateur(s)"),
        "{}",
        reply.text()
    );
    assert!(!reply.text().contains("alice"), "{}", reply.text());
}

/// F313: one profile that cannot be read refuses the whole list, and
/// says whose.
#[tokio::test]
async fn a_profile_not_read_refuses_the_list_and_names_the_member() {
    let mut link = FakeLink::new();
    link.profiles.remove(0);
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(reply.is_refused());
    let text = reply.text();
    assert!(
        text.starts_with("Profil de user_id 1 (« alice ») non lu, aucune liste donnée."),
        "{text}"
    );
    assert!(!text.contains("utilisateur(s) connecté(s)"), "{text}");
}

/// F312, F313: the parts the server disables are named once, and marked
/// on the fields an admin still reads.
#[tokio::test]
async fn disabled_parts_are_told_and_marked() {
    let mut link = FakeLink::new();
    link.presence.features.photos = FeatureState::Disabled;
    link.presence.features.taglines = FeatureState::Disabled;
    link.profiles[0].avatar = Some(AvatarId::new("photo_1").unwrap());
    let reply = run(&mut link, "list_users", json!({})).await;
    let text = reply.text();
    assert!(
        text.contains("Parties du profil désactivées sur ce serveur : photos, accroches."),
        "{text}"
    );
    assert!(text.contains("photo (partie désactivée) : oui"), "{text}");
    assert!(
        text.contains("accroche (partie désactivée) : aucune"),
        "{text}"
    );
    assert!(text.contains("\n  liens : aucun"), "{text}");

    let mut link = FakeLink::new();
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(!reply.text().contains("désactivée"), "{}", reply.text());
}

/// F286: "invisible" is only read about this session itself.
#[tokio::test]
async fn this_session_reads_itself_invisible() {
    let mut link = FakeLink::new();
    link.profiles[1].status = Some(Status::Invisible);
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(
        reply
            .text()
            .contains("(admin, cette session)\n  statut : invisible ;"),
        "{}",
        reply.text()
    );
}

/// F85, F313: a member is refused before any profile is asked.
#[tokio::test]
async fn a_refused_list_asks_no_profile() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::Forbidden));
    let reply = run(&mut link, "list_users", json!({})).await;
    assert!(reply.is_refused());
    assert!(reply.text().contains("n'est pas admin"), "{}", reply.text());
    assert_eq!(link.sent, [Sent::Presence]);
}

/// F90: kick, ban and unban send the right request.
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

/// A `not_found` refusal says what is missing depending on the tool.
#[tokio::test]
async fn not_found_depends_on_the_tool() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::NotFound));
    let kick = run(&mut link, "kick", json!({ "user_id": 9 })).await;
    assert!(kick.text().contains("pas connecté"));
    let unban = run(&mut link, "unban", json!({ "public_key": key().to_hex() })).await;
    assert!(unban.text().contains("pas bannie"));
}

/// An invalid call does not reach the server.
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

/// Without a connection, the reason is explained.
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

/// F189: the administration tools (MCP, bot) speak French, even
/// when the client interface is in English: they do not go through the
/// interface catalogues.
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
