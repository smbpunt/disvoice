//! Direct messages in the storage tools, on the fake link (F369 to F371):
//! the line « Messages privés » and the picture of the server, the purge
//! planned, refused without `allow_deletions`, then done, and its preview
//! for the admins of the bot.

use disvoice_protocol::{
    CleanupAction, CleanupCount, CleanupTarget, Days, DeletionPolicy, DirectStorage, ErrorCode,
};
use serde_json::json;

use super::fake::{FakeLink, Sent};
use super::{LinkError, call_tool, preview_cleanup};

fn purge(days: u64) -> CleanupAction {
    CleanupAction::DirectMessagesOlderThan {
        days: Days::new(days).unwrap(),
    }
}

/// F369, F371: the direct messages are four totals, the picture of the
/// server is absent or its weight.
#[tokio::test]
async fn storage_tells_the_direct_message_totals_and_the_server_photo() {
    let mut link = FakeLink::new();
    let reply = call_tool(&mut link, "read_storage", json!({})).await;
    let text = reply.text();
    assert!(
        text.contains(
            "- messages privés (totaux seulement) : 0 conversation, 0 message, 0 fichier, 0 o\n"
        ),
        "{text}"
    );
    assert!(text.contains("- photo du serveur : aucune\n"), "{text}");

    link.storage.direct_messages = DirectStorage {
        conversations: 3,
        messages: 1_240,
        files: 85,
        bytes: 310 * 1024 * 1024,
    };
    link.storage.server_photo_bytes = 20_000;
    let text = call_tool(&mut link, "read_storage", json!({}))
        .await
        .text()
        .to_owned();
    assert!(
        text.contains(
            "- messages privés (totaux seulement) : 3 conversations, 1240 messages, 85 \
             fichiers, 310 Mio\n"
        ),
        "{text}"
    );
    assert!(text.contains("- photo du serveur : 19,5 Kio\n"), "{text}");
}

/// F370, F371: the purge goes to the server as `direct_messages_older_than`,
/// without reading the storage first, and its plan says what would leave.
#[tokio::test]
async fn the_purge_is_planned_by_its_count() {
    let mut link = FakeLink::new();
    link.cleanup = CleanupCount {
        messages: 12,
        files: 2,
        bytes: 4096,
    };
    let arguments = json!({ "kind": "direct_messages_older_than", "days": 30 });
    let reply = call_tool(&mut link, "plan_cleanup", arguments).await;
    let text = reply.text();
    assert!(!reply.is_refused(), "{text}");
    assert!(
        text.starts_with(
            "Nettoyage : supprimer les messages privés de plus de 30 jours (épinglés épargnés) \
             et leurs fichiers. Rien n'est encore supprimé. Partirait : 12 messages, 2 \
             fichiers, 4 Kio."
        ),
        "{text}"
    );
    assert!(text.contains("allow_deletions"), "{text}");
    assert_eq!(
        link.sent,
        [Sent::PlanCleanup(CleanupTarget::from(purge(30)))]
    );
}

/// F371: without `allow_deletions` the server refuses the purge; with it,
/// what left is told.
#[tokio::test]
async fn the_purge_needs_allow_deletions() {
    let mut link = FakeLink::new();
    link.refusal = Some(LinkError::Rejected(ErrorCode::DeletionsNotAllowed));
    let arguments = json!({ "kind": "direct_messages_older_than", "days": 7 });
    let reply = call_tool(&mut link, "apply_cleanup", arguments.clone()).await;
    assert!(reply.is_refused());
    assert!(
        reply.text().contains("Rien n'a été supprimé"),
        "{}",
        reply.text()
    );
    assert_eq!(
        link.sent,
        [Sent::ApplyCleanup(purge(7), DeletionPolicy::Refuse)]
    );

    link.refusal = None;
    link.cleanup = CleanupCount {
        messages: 1,
        files: 0,
        bytes: 0,
    };
    let mut allowed = arguments;
    allowed["allow_deletions"] = json!(true);
    let reply = call_tool(&mut link, "apply_cleanup", allowed).await;
    assert_eq!(
        reply.text(),
        "Nettoyage fait : supprimer les messages privés de plus de 7 jours (épinglés \
         épargnés) et leurs fichiers. Parti : 1 message, 0 fichier, 0 o."
    );
    assert_eq!(
        link.sent[1],
        Sent::ApplyCleanup(purge(7), DeletionPolicy::Allow)
    );
}

/// F94, F371: the preview the bot posts with its code is the count, with
/// no instruction for the LLM.
#[tokio::test]
async fn the_purge_preview_is_for_humans() {
    let mut link = FakeLink::new();
    link.cleanup = CleanupCount {
        messages: 5,
        files: 1,
        bytes: 1024,
    };
    let preview = preview_cleanup(&mut link, purge(90)).await.unwrap();
    assert_eq!(
        preview.text,
        "Nettoyage : supprimer les messages privés de plus de 90 jours (épinglés épargnés) et \
         leurs fichiers. Rien n'est encore supprimé. Partirait : 5 messages, 1 fichier, 1 Kio."
    );
}
