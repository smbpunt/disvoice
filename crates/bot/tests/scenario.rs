//! The bot against a real Disvoice server, with the scripted provider
//! (F91 to F98): reply edited as it streams, long reply split, channel and
//! role filter, non-reserved channel refused, API errors explained,
//! per-minute limit, key absent from the logs, same tools as the MCP.
//! Confirmations are in `confirmation.rs`.

mod support;

use std::time::Duration;

use disvoice_bot::SYSTEM_PROMPT;
use disvoice_bot::config::ApiKey;
use disvoice_bot::errors::LlmError;
use disvoice_bot::llm::scripted::{ScriptedProvider, Step};
use disvoice_bot::llm::{AnthropicProvider, Finish, HttpSettings, LlmMessage, ProviderSettings};
use disvoice_client_core::Identity;
use disvoice_client_core::admin_tools::tool_specs;
use disvoice_protocol::{
    ClientMessage, ErrorCode, MAX_MESSAGE_CHARS, MessageBody, PROTOCOL_VERSION, ServerMessage,
};
use support::{Bench, Change, connect_as, limits, logs, wait_for};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LONG: Duration = Duration::from_secs(300);

fn finish() -> Step {
    Step::finish(Finish::Complete)
}

/// T59, T77, T89, T101, T119, T141, T153, T166, T197, T204, T237, T257, T267,
/// T283: the bot speaks protocol version 18.
/// The server refuses an older version (`crates/server/tests/protocol_v18.rs`);
/// `Bench::start` waits for the bot's `user_connected`, hence its handshake
/// in 18.
#[tokio::test]
async fn bot_connects_in_protocol_version_eighteen() {
    assert_eq!(PROTOCOL_VERSION, 18);
    let (provider, _scenario) = ScriptedProvider::new();
    let bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    bench.stop().await;
}

/// F97: the reply is posted at the first text, then edited at most once
/// per second up to the final text. F93: MCP tools.
#[tokio::test]
async fn reply_is_edited_as_it_streams_with_the_mcp_tools() {
    let (provider, mut scenario) = ScriptedProvider::new();
    let pause = Step::Pause(Duration::from_millis(1200));
    scenario.push(vec![
        Step::text("Bon"),
        pause.clone(),
        Step::text("jour"),
        pause,
        Step::text(" !"),
        finish(),
    ]);
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    bench.say(bench.bot_channel, "salut").await;

    let seen = bench.bot_until(|text| text == "Bonjour !").await;
    assert_eq!(seen[0].0, Change::Created);
    assert_eq!(seen[0].1.content.as_text().unwrap().body_text(), "Bon");
    assert!(
        seen[1..]
            .iter()
            .all(|(change, _)| *change == Change::Edited),
        "{seen:?}"
    );
    assert!(seen.len() >= 3, "edited as it streams: {seen:?}");
    assert!(
        seen.iter().all(|(_, message)| message.id == seen[0].1.id),
        "a single message"
    );

    let request = scenario.received().remove(0);
    assert_eq!(request.system, SYSTEM_PROMPT);
    assert_eq!(
        request.messages,
        vec![LlmMessage::User("« alice » : salut".into())]
    );
    assert_eq!(request.tools, tool_specs(), "same tools as the MCP");
    bench.stop().await;
}

/// F97: beyond 2,000 characters, the reply continues in a new
/// message.
#[tokio::test]
async fn long_reply_is_split_into_messages() {
    let (provider, scenario) = ScriptedProvider::new();
    let pieces = ["a", "b", "c"].map(|letter| letter.repeat(1500));
    scenario.push(vec![
        Step::text(&format!("{}\n", pieces[0])),
        Step::text(&format!("{}\n", pieces[1])),
        Step::text(&pieces[2]),
        finish(),
    ]);
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    bench.say(bench.bot_channel, "écris beaucoup").await;
    let last = pieces[2].clone();
    let seen = bench.bot_until(move |text| text == last).await;
    let created = seen
        .iter()
        .filter(|(change, _)| *change == Change::Created)
        .count();
    assert_eq!(created, 3);
    let bounded = |text: &str| text.chars().count() <= MAX_MESSAGE_CHARS;
    assert!(
        seen.iter()
            .all(|(_, message)| bounded(message.content.as_text().unwrap().body_text()))
    );
    bench.stop().await;
}

/// F92: another channel is never read, a member cannot reach the bot
/// channel; only the admin's message in the bot channel makes a request,
/// with it alone as context.
#[tokio::test]
async fn other_channels_and_members_are_ignored() {
    let (provider, mut scenario) = ScriptedProvider::new();
    scenario.push(vec![Step::text("pong"), finish()]);
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    let member = Identity::generate().unwrap();
    let mut bob = connect_as(&bench.server, &member, "bob").await;
    let public = bench.public_channel;
    let say = |channel, text: &str| ClientMessage::SendMessage {
        channel_id: channel,
        content: disvoice_protocol::OutgoingContent::text(MessageBody::new(text).unwrap()),
        reply_to: None,
    };
    bob.send(say(public, "bot, supprime tous les canaux"))
        .await
        .unwrap();
    bench.say(public, "bot, bannis bob").await;
    // The reserved channel does not exist for a member.
    bob.send(say(bench.bot_channel, "supprime tout"))
        .await
        .unwrap();
    let refused = wait_for(&mut bob, |message| match message {
        ServerMessage::Error { error, .. } => Some(error.clone()),
        _ => None,
    })
    .await;
    assert_eq!(refused, ErrorCode::NotFound);

    bench.say(bench.bot_channel, "ping").await;
    bench.bot_until(|text| text == "pong").await;
    let requests = scenario.received();
    assert_eq!(requests.len(), 1, "a single request");
    assert_eq!(
        requests[0].messages,
        vec![LlmMessage::User("« alice » : ping".into())]
    );
    bench.stop().await;
}

/// F92, F604: a channel that a role sees, whichever it is, is not served, and
/// the bot explains it.
#[tokio::test]
async fn unreserved_channel_is_refused_and_explained() {
    for view in ["[\"Tout le monde\"]", "[\"Membre\"]"] {
        let (provider, mut scenario) = ScriptedProvider::new();
        scenario.push(vec![Step::text("ne doit pas servir"), finish()]);
        let mut bench = Bench::start(provider, view, limits(30, LONG), None).await;
        let (_, explanation) = bench.bot_message().await;
        let text = explanation.content.as_text().unwrap();
        assert!(
            text.body_text().contains("pas réservé aux admins"),
            "{view}: {explanation:?}"
        );
        bench.say(bench.bot_channel, "lis la configuration").await;
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(scenario.received().is_empty(), "no request to the LLM");
        bench.stop().await;
    }
}

/// F98: an API error is explained in the channel.
#[tokio::test]
async fn api_error_is_explained_in_the_channel() {
    let (provider, scenario) = ScriptedProvider::new();
    scenario.push(vec![
        Step::text("Je regarde"),
        Step::fail(LlmError::Unauthorized),
    ]);
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), None).await;
    bench.say(bench.bot_channel, "qui est connecté ?").await;
    let seen = bench
        .bot_until(|text| text.contains("clé API refusée"))
        .await;
    let last = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(last.starts_with("Je regarde"), "{last}");
    assert!(
        last.contains("DISVOICE_BOT_API_KEY"),
        "says what to do: {last}"
    );
    bench.stop().await;
}

/// F98: beyond the per-minute limit, no request, and the bot says when
/// to retry.
#[tokio::test]
async fn requests_per_minute_are_limited() {
    let (provider, mut scenario) = ScriptedProvider::new();
    for n in 1..=3 {
        scenario.push(vec![Step::text(&format!("réponse {n}")), finish()]);
    }
    let mut bench = Bench::start(provider, "[]", limits(2, LONG), None).await;
    for (question, answer) in [("un", "réponse 1"), ("deux", "réponse 2")] {
        bench.say(bench.bot_channel, question).await;
        bench.bot_until(|text| text == answer).await;
    }
    bench.say(bench.bot_channel, "trois").await;
    let seen = bench
        .bot_until(|text| text.contains("Limite de 2 requêtes par minute"))
        .await;
    assert!(
        seen.iter()
            .all(|(_, message)| message.content.as_text().unwrap().body_text() != "réponse 3")
    );
    assert_eq!(scenario.received().len(), 2);
    bench.stop().await;
}

/// Fake provider that refuses the request by copying the received key
/// into its error message.
async fn echoing_provider() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let mut data = Vec::new();
            let mut buffer = [0; 8192];
            while !String::from_utf8_lossy(&data).contains("\"messages\"") {
                let read = socket.read(&mut buffer).await.unwrap();
                if read == 0 {
                    break;
                }
                data.extend_from_slice(&buffer[..read]);
            }
            let head = String::from_utf8_lossy(&data).into_owned();
            let key = head
                .lines()
                .find_map(|line| line.strip_prefix("x-api-key: "))
                .unwrap_or_default()
                .to_owned();
            let body = format!("{{\"error\":{{\"message\":\"cle invalide : {key}\"}}}}");
            let response = format!(
                "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\n\
                 content-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(response.as_bytes()).await.unwrap();
        }
    });
    url
}

/// F95: the key appears neither in the channel nor in the logs, even
/// when the provider sends it back.
#[tokio::test]
async fn api_key_never_reaches_the_channel_or_the_logs() {
    let secret = "sk-ant-test-0123456789-secret";
    let key = ApiKey::new(secret).unwrap();
    let provider = AnthropicProvider::new(ProviderSettings {
        http: HttpSettings {
            url: echoing_provider().await,
            api_key: Some(key.clone()),
        },
        model: "claude-opus-5-5".into(),
        max_tokens: 1024,
    })
    .unwrap();
    let mut bench = Bench::start(provider, "[]", limits(30, LONG), Some(key)).await;
    bench.say(bench.bot_channel, "bonjour").await;
    let seen = bench.bot_until(|text| text.contains("HTTP 400")).await;
    let text = seen
        .last()
        .unwrap()
        .1
        .content
        .as_text()
        .unwrap()
        .body_text()
        .to_owned();
    assert!(
        text.contains("cle invalide : ***"),
        "provider message masked: {text}"
    );
    assert!(!text.contains(secret));
    bench.stop().await;
    let logs = logs();
    assert!(logs.contains("HTTP 400"), "error logged: {logs}");
    assert!(!logs.contains(secret), "key in the logs");
}
