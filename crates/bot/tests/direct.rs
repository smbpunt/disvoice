//! Direct messages around the bot, against a real server (F371): a direct
//! message written to the bot gets no answer and runs nothing, not even a
//! confirmation code; the purge of the old direct messages is planned,
//! confirmed and done like any cleanup, without showing anything of the
//! conversations.

mod support;

use std::sync::Arc;
use std::time::Duration;

use disvoice_bot::llm::scripted::{ScriptedProvider, Step};
use disvoice_bot::llm::{Finish, LlmRequest};
use disvoice_client_core::{Connection, Identity};
use disvoice_protocol::{
    ChannelId, ClientMessage, ConversationName, DirectEvent, DirectRequest, DisconnectReason,
    FileRequest, GroupInvitees, MessageBody, OutgoingContent, ServerMessage, Timestamp, UserId,
};
use disvoice_server::ManualClock;
use serde_json::json;
use support::{BOT_NICKNAME, Bench, codes_in, connect_as, limits, wait_for};

const LONG: Duration = Duration::from_secs(300);
const DAY_SECONDS: i64 = 24 * 60 * 60;

fn reply(text: &str) -> Vec<Step> {
    vec![Step::text(text), Step::finish(Finish::Complete)]
}

/// Everything the LLM was sent, as text.
fn sent_to_llm(requests: &[LlmRequest]) -> String {
    format!("{requests:?}")
}

/// A request of protocol 9 that answers with a conversation: its place.
async fn conversation(connection: &mut Connection, request: DirectRequest) -> ChannelId {
    connection
        .send(ClientMessage::Direct(request))
        .await
        .unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::Direct(DirectEvent::Conversation { conversation, .. }) => {
            Some(conversation.parts().channel_id)
        }
        _ => None,
    })
    .await
}

/// Posts `text` in `place` and waits for its echo.
async fn write(connection: &mut Connection, place: ChannelId, text: &str) {
    let message = ClientMessage::SendMessage {
        channel_id: place,
        content: OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: None,
    };
    connection.send(message).await.unwrap();
    wait_for(connection, |message| match message {
        ServerMessage::MessageCreated { message } => (message.channel_id == place).then_some(()),
        _ => None,
    })
    .await;
}

/// Reads the admin's messages up to the bot's `text` in its channel; no
/// bot message may appear anywhere else meanwhile.
async fn bot_says_only_in_its_channel(bench: &mut Bench, text: &str) {
    let (channel, wanted) = (bench.bot_channel, text.to_owned());
    wait_for(&mut bench.admin, |message| {
        let ServerMessage::MessageCreated { message } = message else {
            return None;
        };
        if message.author_nickname.as_str() != BOT_NICKNAME {
            return None;
        }
        assert_eq!(
            message.channel_id, channel,
            "bot message elsewhere: {message:?}"
        );
        (message.content.as_text().unwrap().body_text() == wanted).then_some(())
    })
    .await;
}

/// F371: an admin writes to the bot in a direct message, a request then a
/// confirmation code, then in a named group with the bot: no answer, no
/// turn of the LLM, nothing done, nothing in the logs. The
/// witnesses: the bot still answers in its channel, and the code still
/// confirms there.
#[tokio::test]
async fn a_direct_message_to_the_bot_gets_no_answer_and_runs_nothing() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    scenario.push(reply("Salut."));
    bench.say(bench.bot_channel, "bonjour").await;
    let seen = bench.bot_until(|text| text == "Salut.").await;
    let bot_id = seen.last().unwrap().1.author_id;
    let mut bob = connect_as(&bench.server, &Identity::generate().unwrap(), "bob").await;
    let bob_id = bob.welcome().user_id.get();
    scenario.push(vec![
        Step::tool("k", "kick", json!({ "user_id": bob_id })),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(reply("J'attends."));
    bench.say(bench.bot_channel, "expulse bob").await;
    let seen = bench
        .bot_until(|text| codes_in(text).len() == 1 && text.contains("J'attends."))
        .await;
    let code = codes_in(
        seen.last()
            .unwrap()
            .1
            .content
            .as_text()
            .unwrap()
            .body_text(),
    )
    .remove(0);
    assert_eq!(scenario.received().len(), 3);

    let open = DirectRequest::OpenDirect { user_id: bot_id };
    let place = conversation(&mut bench.admin, open).await;
    write(
        &mut bench.admin,
        place,
        "mp-confidentiel : liste les connectés",
    )
    .await;
    write(&mut bench.admin, place, &format!("confirmer {code}")).await;
    let group = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(vec![bot_id, bob.welcome().user_id]).unwrap(),
        name: Some(ConversationName::new("groupe-confidentiel").unwrap()),
    };
    let place = conversation(&mut bench.admin, group).await;
    write(
        &mut bench.admin,
        place,
        "mp-confidentiel en groupe : bannis bob",
    )
    .await;

    scenario.push(reply("Toujours là."));
    bench.say(bench.bot_channel, "tu es là ?").await;
    bot_says_only_in_its_channel(&mut bench, "Toujours là.").await;
    let requests = scenario.received();
    assert_eq!(requests.len(), 1, "one turn, for the channel only");
    let sent = sent_to_llm(&requests);
    let logs = support::logs();
    assert!(logs.contains("server connection"), "the logs are captured");
    for secret in ["mp-confidentiel", "groupe-confidentiel"] {
        assert!(!sent.contains(secret), "{secret} sent to the LLM");
        assert!(!logs.contains(secret), "{secret} in the logs");
    }

    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    let reason = wait_for(&mut bob, |message| match message {
        ServerMessage::Disconnected { reason } => Some(*reason),
        _ => None,
    })
    .await;
    assert_eq!(
        reason,
        DisconnectReason::Kicked,
        "the code was still unused"
    );
    bench
        .bot_until(|text| text.starts_with("Confirmé et exécuté"))
        .await;
    bench.stop().await;
}

/// Plume writes to Zephyr, then in a group named with Zephyr and Alice.
async fn fill(bench: &mut Bench) -> [UserId; 2] {
    let mut plume = connect_as(&bench.server, &Identity::generate().unwrap(), "plume").await;
    let zephyr = connect_as(&bench.server, &Identity::generate().unwrap(), "zephyr").await;
    let zephyr_id = zephyr.welcome().user_id;
    let open = DirectRequest::OpenDirect { user_id: zephyr_id };
    let place = conversation(&mut plume, open).await;
    write(&mut plume, place, "texte-confidentiel").await;
    let group = DirectRequest::CreateGroup {
        user_ids: GroupInvitees::new(vec![zephyr_id, bench.admin.welcome().user_id]).unwrap(),
        name: Some(ConversationName::new("groupe-confidentiel").unwrap()),
    };
    let place = conversation(&mut plume, group).await;
    write(&mut plume, place, "message-de-groupe").await;
    [plume.welcome().user_id, zephyr_id]
}

/// Messages of the direct messages, in the storage view of the admin.
async fn direct_messages(bench: &mut Bench) -> u64 {
    let fetch = ClientMessage::Files(FileRequest::FetchStorage);
    bench.admin.send(fetch).await.unwrap();
    wait_for(&mut bench.admin, |message| match message {
        ServerMessage::Storage(report) => Some(report.direct_messages.messages),
        _ => None,
    })
    .await
}

/// F262, F371: the purge of the direct messages goes through the code like
/// any cleanup; the bot and the LLM see only its count.
#[tokio::test]
async fn the_bot_purges_old_direct_messages_once_confirmed() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let clock = Arc::new(ManualClock::new(Timestamp(1_795_804_200_000)));
    let limits = limits(30, LONG);
    let mut bench =
        Bench::start_clocked(provider, "admins", limits, None, Some(clock.clone())).await;
    let participants = fill(&mut bench).await;
    clock.advance_seconds(10 * DAY_SECONDS);
    let purge = json!({ "kind": "direct_messages_older_than", "days": 7, "allow_deletions": true });
    scenario.push(vec![
        Step::tool("c", "apply_cleanup", purge),
        Step::finish(Finish::ToolUse),
    ]);
    scenario.push(reply("J'attends votre confirmation."));
    bench
        .say(
            bench.bot_channel,
            "supprime les messages privés de plus de 7 jours",
        )
        .await;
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
    assert!(
        prompt.contains("messages privés de plus de 7 jours"),
        "{prompt}"
    );
    assert!(
        prompt.contains("Partirait : 2 messages, 0 fichier, 0 o"),
        "{prompt}"
    );
    assert_eq!(direct_messages(&mut bench).await, 2, "nothing removed yet");
    let code = codes_in(&prompt).remove(0);
    bench
        .say(bench.bot_channel, &format!("confirmer {code}"))
        .await;
    let seen = bench.bot_until(|text| text.starts_with("Confirmé")).await;
    let done = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(done.contains("Parti : 2 messages"), "{done}");
    assert_eq!(direct_messages(&mut bench).await, 0);

    let mut shown = sent_to_llm(&scenario.received());
    shown.push_str(&prompt);
    shown.push_str(&done);
    let secrets = [
        "texte-confidentiel",
        "groupe-confidentiel",
        "message-de-groupe",
    ];
    for secret in secrets.into_iter().chain(["plume", "zephyr"]) {
        assert!(!shown.contains(secret), "{secret} in {shown}");
    }
    for user in participants {
        assert!(!shown.contains(&format!("user_id {user} ")), "{user}");
    }
    bench.stop().await;
}
