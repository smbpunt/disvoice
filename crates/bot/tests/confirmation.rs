//! Code confirmation against a real server (F94): deletion not done
//! without confirmation then done after, kick and ban confirmed, wrong or
//! expired code. The bot's code does the checking; the LLM is not given
//! the code in the turn that creates it, and only an admin's message
//! confirms.

mod support;

use std::time::Duration;

use disvoice_bot::llm::scripted::{ScriptedProvider, Step};
use disvoice_bot::llm::{Finish, LlmMessage};
use disvoice_client_core::{Connection, Identity};
use disvoice_protocol::{ClientMessage, DisconnectReason, MessageBody, ServerMessage};
use serde_json::json;
use support::{Bench, codes_in, connect_as, limits, messages_in, wait_for};

/// Settings of a server open to everyone.
const OPEN_DEFAULTS: &str = include_str!("../../server/tests/open_defaults.toml");

const LONG: Duration = Duration::from_secs(300);

/// Wanted TOML: the bench configuration without the `jeux` channel.
fn without_games(bench: &Bench) -> String {
    format!(
        "config_version = 3\nname = \"Test\"\nmax_users = 10\n\
         admins = [\"{}\", \"{}\"]\n{OPEN_DEFAULTS}[network]\nbind_address = \"127.0.0.1\"\nwebsocket_port = 0\n\
         audio_port = 0\n[[channels]]\nid = {}\nname = \"accueil\"\ntype = \"text\"\n\
         [[channels]]\nid = {}\nname = \"bot\"\ntype = \"text\"\nview = []\n",
        bench.admin_key,
        bench.bot_key,
        bench.public_channel.get(),
        bench.bot_channel.get()
    )
}

/// Final text of the bot message that asks for a confirmation.
async fn confirmation_prompt(bench: &mut Bench, codes: usize) -> String {
    let seen = bench
        .bot_until(|text| codes_in(text).len() == codes && text.contains("attends"))
        .await;
    seen.last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned()
}

/// Tool results of the last request received.
fn tool_results(messages: &[LlmMessage]) -> String {
    match messages.last() {
        Some(LlmMessage::ToolResults(results)) => results
            .iter()
            .map(|result| result.content.clone())
            .collect::<Vec<_>>()
            .join("\n"),
        other => panic!("tool results expected: {other:?}"),
    }
}

/// The deletion is done only after an admin's "confirmer CODE"; the plan,
/// computed by the server, is posted in the clear.
#[tokio::test]
async fn deletion_is_applied_only_after_confirmation() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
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
    assert!(prompt.contains("jeux"), "plan in the clear: {prompt}");
    let code = codes_in(&prompt).remove(0);
    let config = bench.admin.get_config().await.unwrap();
    assert!(
        config.toml.as_str().contains("\"jeux\""),
        "nothing is deleted before"
    );
    let requests = scenario.received();
    assert_eq!(requests.len(), 2);
    let results = tool_results(&requests[1].messages);
    assert!(results.contains("NON exécutée"), "{results}");
    assert!(
        !results.contains(&code),
        "the tool results do not carry the code"
    );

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
        "the confirmation does not go through the LLM"
    );
    bench.stop().await;
}

/// F262: a cleanup is done only after an admin's "confirmer CODE"; what
/// it would remove, computed by the server, is posted in the clear.
#[tokio::test]
async fn cleanup_is_applied_only_after_confirmation() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    let public = bench.public_channel;
    for text in ["un", "deux", "trois"] {
        bench.say(public, text).await;
    }
    assert_eq!(messages_in(&mut bench, public).await, 3);
    let cleanup = json!({
        "kind": "channel_messages",
        "channel_id": public.get(),
        "allow_deletions": true,
    });
    scenario.push(vec![
        Step::tool("c", "apply_cleanup", cleanup),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(vec![
        Step::text("J'attends votre confirmation."),
        Step::finish(Finish::Complete),
    ]);
    bench.say(bench.bot_channel, "vide #accueil").await;

    let prompt = confirmation_prompt(&mut bench, 1).await;
    assert!(prompt.contains("vider « #accueil »"), "{prompt}");
    assert!(prompt.contains("3 messages"), "plan in the clear: {prompt}");
    let code = codes_in(&prompt).remove(0);
    assert_eq!(
        messages_in(&mut bench, public).await,
        3,
        "nothing is removed before"
    );
    let requests = scenario.received();
    let results = tool_results(&requests[1].messages);
    assert!(results.contains("NON exécutée"), "{results}");
    assert!(
        !results.contains(&code),
        "the tool results do not carry the code"
    );

    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    let done = bench
        .bot_until(|text| text.starts_with("Confirmé et exécuté"))
        .await;
    let done = done
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(done.contains("Parti : 3 messages"), "{done}");
    assert_eq!(messages_in(&mut bench, public).await, 0);
    assert!(
        scenario.received().is_empty(),
        "the confirmation does not go through the LLM"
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

/// Kick and ban, requested together: two codes, each action done at its
/// confirmation.
#[tokio::test]
async fn kick_and_ban_are_done_once_confirmed() {
    let (provider, scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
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
    assert!(prompt.contains("expulser « bob »"), "{prompt}");
    assert!(prompt.contains("bannir « carol »"), "{prompt}");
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

/// A wrong or expired code does nothing, and the bot says so.
#[tokio::test]
async fn wrong_or_expired_code_does_nothing() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "[]", limits(30, Duration::from_secs(1)), None).await;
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

    // Bob is still there: his message reaches the admin.
    let body = MessageBody::new("toujours là").unwrap();
    let public = bench.public_channel;
    bob.send(ClientMessage::SendMessage {
        channel_id: public,
        content: disvoice_protocol::OutgoingContent::text(body),
        reply_to: None,
    })
    .await
    .unwrap();
    wait_for(&mut bench.admin, |message| match message {
        ServerMessage::MessageCreated { message } => {
            (message.content.as_text().unwrap().body_text() == "toujours là").then_some(())
        }
        _ => None,
    })
    .await;
    assert_eq!(
        scenario.received().len(),
        2,
        "the confirmations do not go through the LLM"
    );
    bench.stop().await;
}

/// F94: an `apply_config` with `allow_deletions` on the configuration
/// already in place removes nothing: no code, and the LLM learns why.
#[tokio::test]
async fn configuration_already_in_place_gets_no_code() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    let config = bench.admin.get_config().await.unwrap();
    let arguments = json!({
        "toml": config.toml.as_str(),
        "base_revision": config.revision.to_string(),
        "allow_deletions": true,
    });
    scenario.push(vec![
        Step::tool("a", "apply_config", arguments),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(vec![
        Step::text("Rien à changer."),
        Step::finish(Finish::Complete),
    ]);
    bench
        .say(bench.bot_channel, "réapplique la configuration")
        .await;
    let seen = bench
        .bot_until(|text| text.contains("Rien à changer"))
        .await;
    for (_, message) in &seen {
        let text = message.content.as_text().unwrap().body_text();
        assert!(codes_in(text).is_empty(), "no code: {text}");
    }
    let requests = scenario.received();
    let results = tool_results(&requests[1].messages);
    assert!(results.contains("sans objet"), "{results}");
    assert!(results.contains("Aucun changement"), "{results}");
    bench.stop().await;
}

/// F94: a confirmed action that the server refuses is told to the admins
/// without the instructions meant for the LLM.
#[tokio::test]
async fn a_refusal_after_confirmation_is_told_to_the_admins() {
    let (provider, scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    let (bob, bob_id) = member(&bench, "bob").await;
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
    drop(bob);
    wait_for(&mut bench.admin, |message| match message {
        ServerMessage::UserDisconnected { user_id } => (user_id.get() == bob_id).then_some(()),
        _ => None,
    })
    .await;
    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    let seen = bench
        .bot_until(|text| text.starts_with("Confirmé, mais refusé"))
        .await;
    let text = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(text.contains("introuvable"), "{text}");
    for word in ["list_users", "réessayer", "rappeler"] {
        assert!(!text.contains(word), "no instruction for the LLM: {text}");
    }
    bench.stop().await;
}
