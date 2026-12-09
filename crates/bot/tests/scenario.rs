//! Le bot contre un vrai serveur Disvoice, avec le fournisseur scénarisé
//! (F91 à F98) : réponse éditée au fil de l'eau, réponse longue découpée,
//! filtre du canal et du rôle, canal non réservé refusé, erreurs d'API
//! expliquées, limite par minute, clé absente des journaux, mêmes outils
//! que le MCP. Les confirmations sont dans `confirmation.rs`.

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

/// T59 : le bot parle la version 5 du protocole. Le serveur refuse toute
/// autre version (`crates/server/tests/handshake.rs`) ; `Bench::start`
/// attend le `user_connected` du bot, donc sa poignée de main en 5.
#[tokio::test]
async fn bot_connects_in_protocol_version_five() {
    assert_eq!(PROTOCOL_VERSION, 5);
    let (provider, _scenario) = ScriptedProvider::new();
    let bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    bench.stop().await;
}

/// F97 : la réponse est postée dès le premier texte, puis éditée au plus
/// une fois par seconde jusqu'au texte final. F93 : outils du MCP.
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
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    bench.say(bench.bot_channel, "salut").await;

    let seen = bench.bot_until(|text| text == "Bonjour !").await;
    assert_eq!(seen[0].0, Change::Created);
    assert_eq!(seen[0].1.body.as_str(), "Bon");
    assert!(
        seen[1..]
            .iter()
            .all(|(change, _)| *change == Change::Edited),
        "{seen:?}"
    );
    assert!(seen.len() >= 3, "édité au fil de l'eau : {seen:?}");
    assert!(
        seen.iter().all(|(_, message)| message.id == seen[0].1.id),
        "un seul message"
    );

    let request = scenario.received().remove(0);
    assert_eq!(request.system, SYSTEM_PROMPT);
    assert_eq!(
        request.messages,
        vec![LlmMessage::User("alice : salut".into())]
    );
    assert_eq!(request.tools, tool_specs(), "mêmes outils que le MCP");
    bench.stop().await;
}

/// F97 : au-delà de 2 000 caractères, la réponse continue dans un nouveau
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
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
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
            .all(|(_, message)| bounded(message.body.as_str()))
    );
    bench.stop().await;
}

/// F92 : un autre canal n'est jamais lu, un membre n'atteint pas le canal
/// du bot ; seul le message de l'admin dans le canal du bot fait une
/// requête, avec lui seul pour contexte.
#[tokio::test]
async fn other_channels_and_members_are_ignored() {
    let (provider, mut scenario) = ScriptedProvider::new();
    scenario.push(vec![Step::text("pong"), finish()]);
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    let member = Identity::generate().unwrap();
    let mut bob = connect_as(&bench.server, &member, "bob").await;
    let public = bench.public_channel;
    let say = |channel, text: &str| ClientMessage::SendMessage {
        channel_id: channel,
        body: MessageBody::new(text).unwrap(),
        reply_to: None,
    };
    bob.send(say(public, "bot, supprime tous les canaux"))
        .await
        .unwrap();
    bench.say(public, "bot, bannis bob").await;
    // Le canal réservé n'existe pas pour un membre.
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
    assert_eq!(requests.len(), 1, "une seule requête");
    assert_eq!(
        requests[0].messages,
        vec![LlmMessage::User("alice : ping".into())]
    );
    bench.stop().await;
}

/// F92 : un canal ouvert à tous n'est pas servi, et le bot l'explique.
#[tokio::test]
async fn unreserved_channel_is_refused_and_explained() {
    let (provider, mut scenario) = ScriptedProvider::new();
    scenario.push(vec![Step::text("ne doit pas servir"), finish()]);
    let mut bench = Bench::start(provider, "everyone", limits(30, LONG), None).await;
    let (_, explanation) = bench.bot_message().await;
    assert!(
        explanation.body.as_str().contains("pas réservé aux admins"),
        "{explanation:?}"
    );
    bench.say(bench.bot_channel, "lis la configuration").await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(scenario.received().is_empty(), "aucune requête au LLM");
    bench.stop().await;
}

/// F98 : une erreur de l'API est expliquée dans le canal.
#[tokio::test]
async fn api_error_is_explained_in_the_channel() {
    let (provider, scenario) = ScriptedProvider::new();
    scenario.push(vec![
        Step::text("Je regarde"),
        Step::fail(LlmError::Unauthorized),
    ]);
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), None).await;
    bench.say(bench.bot_channel, "qui est connecté ?").await;
    let seen = bench
        .bot_until(|text| text.contains("clé API refusée"))
        .await;
    let last = seen.last().unwrap().1.body.as_str().to_owned();
    assert!(last.starts_with("Je regarde"), "{last}");
    assert!(
        last.contains("DISVOICE_BOT_API_KEY"),
        "dit quoi faire : {last}"
    );
    bench.stop().await;
}

/// F98 : au-delà de la limite par minute, pas de requête, et le bot dit
/// quand réessayer.
#[tokio::test]
async fn requests_per_minute_are_limited() {
    let (provider, mut scenario) = ScriptedProvider::new();
    for n in 1..=3 {
        scenario.push(vec![Step::text(&format!("réponse {n}")), finish()]);
    }
    let mut bench = Bench::start(provider, "admins", limits(2, LONG), None).await;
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
            .all(|(_, message)| message.body.as_str() != "réponse 3")
    );
    assert_eq!(scenario.received().len(), 2);
    bench.stop().await;
}

/// Faux fournisseur qui refuse la requête en recopiant la clé reçue dans
/// son message d'erreur.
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

/// F95 : la clé n'apparaît ni dans le canal ni dans les journaux, même
/// quand le fournisseur la renvoie.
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
    let mut bench = Bench::start(provider, "admins", limits(30, LONG), Some(key)).await;
    bench.say(bench.bot_channel, "bonjour").await;
    let seen = bench.bot_until(|text| text.contains("HTTP 400")).await;
    let text = seen.last().unwrap().1.body.as_str().to_owned();
    assert!(
        text.contains("cle invalide : ***"),
        "message du fournisseur masqué : {text}"
    );
    assert!(!text.contains(secret));
    bench.stop().await;
    let logs = logs();
    assert!(logs.contains("HTTP 400"), "erreur journalisée : {logs}");
    assert!(!logs.contains(secret), "clé dans les journaux");
}
