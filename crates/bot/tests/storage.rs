//! Storage around the bot, against a real server (F94, F262): an emptied
//! channel leaves the context (another channel's does not), a cleanup that
//! would remove nothing gets no code, emptying a channel is confirmed once
//! even when messages arrive after the plan.

mod support;

use std::time::Duration;

use disvoice_bot::llm::scripted::{Scenario, ScriptedProvider, Step};
use disvoice_bot::llm::{Finish, LlmMessage};
use disvoice_protocol::{
    ApplyCleanup, ChannelId, CleanupAction, ClientMessage, DeletionPolicy, FileRequest,
    ServerMessage,
};
use serde_json::json;
use support::{Bench, codes_in, limits, messages_in, wait_for};

const LONG: Duration = Duration::from_secs(300);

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

fn reply(text: &str) -> Vec<Step> {
    vec![Step::text(text), Step::finish(Finish::Complete)]
}

/// The human admin empties `channel` and waits for its `history_reset`.
async fn empty(bench: &mut Bench, channel: ChannelId) {
    let apply = ApplyCleanup {
        target: CleanupAction::ChannelMessages {
            channel_id: channel,
        },
        deletions: DeletionPolicy::Allow,
    };
    let message = ClientMessage::Files(FileRequest::ApplyCleanup(apply));
    bench.admin.send(message).await.unwrap();
    wait_for(&mut bench.admin, |message| match message {
        ServerMessage::HistoryReset { channel_id } => (*channel_id == channel).then_some(()),
        _ => None,
    })
    .await;
}

/// `history_reset` of the bot's channel: the bot forgets what it had read
/// there. Another channel emptied changes nothing.
#[tokio::test]
async fn an_emptied_channel_leaves_the_context() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    scenario.push(reply("Noté."));
    bench.say(bench.bot_channel, "retiens 42").await;
    bench.bot_until(|text| text == "Noté.").await;
    assert_eq!(scenario.received().len(), 1);

    // Two messages: a single one would be announced as deleted, not reset.
    let public = bench.public_channel;
    bench.say(public, "bonjour").await;
    bench.say(public, "salut").await;
    empty(&mut bench, public).await;
    scenario.push(reply("Toujours 42."));
    bench.say(bench.bot_channel, "et alors ?").await;
    bench.bot_until(|text| text == "Toujours 42.").await;
    let requests = scenario.received();
    assert_eq!(
        requests[0].messages[0],
        LlmMessage::User("« alice » : retiens 42".into()),
        "another channel emptied: the context stays"
    );

    let channel = bench.bot_channel;
    empty(&mut bench, channel).await;
    scenario.push(reply("Je ne sais plus."));
    bench.say(bench.bot_channel, "quel nombre ?").await;
    bench.bot_until(|text| text == "Je ne sais plus.").await;
    let requests = scenario.received();
    assert_eq!(
        requests[0].messages,
        vec![LlmMessage::User("« alice » : quel nombre ?".into())],
        "nothing from before the reset"
    );
    bench.stop().await;
}

/// F94: a cleanup that would remove nothing is not put on hold: no code,
/// and the LLM learns that there is nothing to do.
#[tokio::test]
async fn nothing_to_remove_gets_no_code() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let cleanup = json!({
        "kind": "channel_files",
        "channel_id": bench.public_channel.get(),
        "allow_deletions": true,
    });
    scenario.push(vec![
        Step::tool("c", "apply_cleanup", cleanup),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(reply("Rien à supprimer."));
    bench
        .say(bench.bot_channel, "supprime les fichiers de #accueil")
        .await;
    let seen = bench
        .bot_until(|text| text.contains("Rien à supprimer"))
        .await;
    for (_, message) in &seen {
        let text = message.content.as_text().unwrap().body_text();
        assert!(codes_in(text).is_empty(), "no code: {text}");
    }
    let requests = scenario.received();
    let results = tool_results(&requests[1].messages);
    assert!(results.contains("sans objet"), "{results}");
    assert!(results.contains("Rien ne partirait"), "{results}");
    bench.stop().await;
}

/// Asks the bot to empty `channel`; the code it gives.
async fn ask_to_empty(bench: &mut Bench, scenario: &Scenario, channel: ChannelId) -> String {
    let cleanup = json!({
        "kind": "channel_messages",
        "channel_id": channel.get(),
        "allow_deletions": true,
    });
    scenario.push(vec![
        Step::tool("c", "apply_cleanup", cleanup),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(reply("J'attends votre confirmation."));
    bench.say(bench.bot_channel, "vide ce canal").await;
    let seen = bench
        .bot_until(|text| codes_in(text).len() == 1 && text.contains("attends"))
        .await;
    let prompt = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(!prompt.contains("allow_deletions"), "{prompt}");
    codes_in(&prompt).remove(0)
}

/// F94, F262: someone writes in the channel between the code and its
/// confirmation; emptying it is still done at once, and the result tells
/// what really left.
#[tokio::test]
async fn emptying_a_channel_is_confirmed_once_despite_new_messages() {
    let (provider, scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let public = bench.public_channel;
    for text in ["un", "deux", "trois"] {
        bench.say(public, text).await;
    }
    assert_eq!(messages_in(&mut bench, public).await, 3);
    let code = ask_to_empty(&mut bench, &scenario, public).await;
    bench.say(public, "quatre").await;
    assert_eq!(messages_in(&mut bench, public).await, 4);
    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    let seen = bench
        .bot_until(|text| text.starts_with("Confirmé") || text.contains("a changé"))
        .await;
    let done = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(done.starts_with("Confirmé et exécuté"), "{done}");
    assert!(done.contains("Parti : 4 messages"), "{done}");
    assert_eq!(messages_in(&mut bench, public).await, 0);
    bench.stop().await;
}

/// F94, F262: the bot empties its own channel. The code, the bot's message
/// and the confirmation are in it, and the confirmation still succeeds at
/// once.
#[tokio::test]
async fn the_bot_empties_its_own_channel_at_once() {
    let (provider, scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let channel = bench.bot_channel;
    let code = ask_to_empty(&mut bench, &scenario, channel).await;
    bench.say(channel, &format!("confirmer {code}")).await;
    let seen = bench
        .bot_until(|text| text.starts_with("Confirmé") || text.contains("a changé"))
        .await;
    let done = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(done.starts_with("Confirmé et exécuté"), "{done}");
    assert!(done.contains("Parti : 3 messages"), "{done}");
    assert_eq!(
        messages_in(&mut bench, channel).await,
        1,
        "only the bot's result is left"
    );
    bench.stop().await;
}
