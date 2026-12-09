//! Confirmation par code contre un vrai serveur (F94) : suppression non
//! faite sans confirmation puis faite après, expulsion et bannissement
//! confirmés, code faux ou expiré. C'est le code du bot qui vérifie, le
//! LLM n'apprend jamais le code.

mod support;

use std::time::Duration;

use disvoice_bot::llm::scripted::{ScriptedProvider, Step};
use disvoice_bot::llm::{Finish, LlmMessage};
use disvoice_client_core::{Connection, Identity};
use disvoice_protocol::{ClientMessage, DisconnectReason, MessageBody, ServerMessage};
use serde_json::json;
use support::{Bench, codes_in, connect_as, limits, wait_for};

const LONG: Duration = Duration::from_secs(300);

/// TOML voulu : la configuration du banc sans le canal `jeux`.
fn without_games(bench: &Bench) -> String {
    format!(
        "config_version = 2\nname = \"Test\"\nmax_users = 10\ndefault_bitrate_kbps = 64\n\
         admins = [\"{}\", \"{}\"]\n[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\n\
         audio_port = 0\n[[channels]]\nid = {}\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nid = {}\nname = \"bot\"\ntype = \"text\"\naudience = \"admins\"\n",
        bench.admin_key,
        bench.bot_key,
        bench.public_channel.get(),
        bench.bot_channel.get()
    )
}

/// Texte final du message du bot qui demande une confirmation.
async fn confirmation_prompt(bench: &mut Bench, codes: usize) -> String {
    let seen = bench
        .bot_until(|text| codes_in(text).len() == codes && text.contains("attends"))
        .await;
    seen.last().unwrap().1.body.as_str().to_owned()
}

/// Résultats d'outils de la dernière requête reçue.
fn tool_results(messages: &[LlmMessage]) -> String {
    match messages.last() {
        Some(LlmMessage::ToolResults(results)) => results
            .iter()
            .map(|result| result.content.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        other => panic!("résultats d'outils attendus : {other:?}"),
    }
}

/// La suppression n'est faite qu'après « confirmer CODE » d'un admin ; le
/// plan, calculé par le serveur, est posté en clair.
#[tokio::test]
async fn deletion_is_applied_only_after_confirmation() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let revision = bench.admin.get_config().await.unwrap().revision.to_string();
    let toml = without_games(&bench);
    scenario.push(vec![
        Step::tool(
            "t1",
            "apply_config",
            json!({ "toml": toml, "base_revision": revision, "allow_deletions": true }),
        ),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(vec![
        Step::text("J'attends votre confirmation."),
        Step::finish(Finish::Complete),
    ]);
    bench.say(bench.bot_channel, "supprime #jeux").await;

    let prompt = confirmation_prompt(&mut bench, 1).await;
    assert!(prompt.contains("jeux"), "plan en clair : {prompt}");
    let code = codes_in(&prompt).remove(0);
    let config = bench.admin.get_config().await.unwrap();
    assert!(
        config.toml.as_str().contains("\"jeux\""),
        "rien n'est supprimé avant"
    );
    let requests = scenario.received();
    assert_eq!(requests.len(), 2);
    let results = tool_results(&requests[1].messages);
    assert!(results.contains("NON exécutée"), "{results}");
    assert!(!results.contains(&code), "le LLM n'apprend pas le code");

    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    wait_for(&mut bench.admin, |message| match message {
        ServerMessage::LayoutChanged { channels, .. } => (!channels
            .iter()
            .any(|channel| channel.name.as_str() == "jeux"))
        .then_some(()),
        _ => None,
    })
    .await;
    bench
        .bot_until(|text| text.starts_with("Confirmé et exécuté"))
        .await;
    assert!(
        scenario.received().is_empty(),
        "la confirmation ne passe pas par le LLM"
    );
    bench.stop().await;
}

async fn member(bench: &Bench, nickname: &str) -> (Connection, u64) {
    let identity = Identity::generate().unwrap();
    let connection = connect_as(&bench.server, &identity, nickname).await;
    let id = connection.welcome().user_id.get();
    (connection, id)
}

async fn disconnection(connection: &mut Connection) -> DisconnectReason {
    wait_for(connection, |message| match message {
        ServerMessage::Disconnected { reason } => Some(*reason),
        _ => None,
    })
    .await
}

/// Expulsion et bannissement, demandés ensemble : deux codes, chaque
/// action faite à sa confirmation.
#[tokio::test]
async fn kick_and_ban_are_done_once_confirmed() {
    let (provider, scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let (mut bob, bob_id) = member(&bench, "bob").await;
    let (mut carol, carol_id) = member(&bench, "carol").await;
    scenario.push(vec![
        Step::tool("k", "kick", json!({ "user_id": bob_id })),
        Step::tool(
            "b",
            "ban",
            json!({ "user_id": carol_id, "duration_seconds": 3600 }),
        ),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(vec![
        Step::text("J'attends."),
        Step::finish(Finish::Complete),
    ]);
    bench
        .say(bench.bot_channel, "expulse bob et bannis carol une heure")
        .await;
    let prompt = confirmation_prompt(&mut bench, 2).await;
    assert!(prompt.contains("expulser bob"), "{prompt}");
    assert!(prompt.contains("bannir carol"), "{prompt}");
    let codes = codes_in(&prompt);

    bench
        .say(bench.bot_channel, &format!("confirmer {}", codes[0]))
        .await;
    assert_eq!(disconnection(&mut bob).await, DisconnectReason::Kicked);
    bench
        .bot_until(|text| text.starts_with("Confirmé et exécuté"))
        .await;
    bench
        .say(bench.bot_channel, &format!("confirmer {}", codes[1]))
        .await;
    assert!(matches!(
        disconnection(&mut carol).await,
        DisconnectReason::Banned { .. }
    ));
    bench.stop().await;
}

/// Un code faux ou expiré ne fait rien, et le bot le dit.
#[tokio::test]
async fn wrong_or_expired_code_does_nothing() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench =
        Bench::start(provider, "admins", limits(30, Duration::from_secs(1)), None).await;
    let (mut bob, bob_id) = member(&bench, "bob").await;
    scenario.push(vec![
        Step::tool("k", "kick", json!({ "user_id": bob_id })),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(vec![
        Step::text("J'attends."),
        Step::finish(Finish::Complete),
    ]);
    bench.say(bench.bot_channel, "expulse bob").await;
    let code = codes_in(&confirmation_prompt(&mut bench, 1).await).remove(0);

    let wrong = if code == "ZZZZZZ" { "YYYYYY" } else { "ZZZZZZ" };
    bench
        .say(bench.bot_channel, &format!("confirmer {wrong}"))
        .await;
    bench.bot_until(|text| text.contains("inconnu")).await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    bench.bot_until(|text| text.contains("expiré")).await;

    // Bob est toujours là : son message arrive chez l'admin.
    let body = MessageBody::new("toujours là").unwrap();
    let public = bench.public_channel;
    bob.send(ClientMessage::SendMessage {
        channel_id: public,
        body,
        reply_to: None,
    })
    .await
    .unwrap();
    wait_for(&mut bench.admin, |message| match message {
        ServerMessage::MessageCreated { message } => {
            (message.body.as_str() == "toujours là").then_some(())
        }
        _ => None,
    })
    .await;
    assert_eq!(
        scenario.received().len(),
        2,
        "les confirmations ne passent pas par le LLM"
    );
    bench.stop().await;
}
