//! Les deux fournisseurs contre un faux serveur HTTP local (F95, F98) :
//! format de la requête (chemin, en-têtes, outils du MCP), deux formats de
//! flux joués en morceaux, appels d'outils, codes 401 et 429. Aucun vrai
//! fournisseur n'est appelé.

use std::time::Duration;

use disvoice_bot::config::ApiKey;
use disvoice_bot::errors::LlmError;
use disvoice_bot::llm::{
    AnthropicProvider, Finish, HttpSettings, LlmEvent, LlmMessage, LlmProvider, LlmRequest,
    OpenAiProvider, ProviderSettings, ToolUse,
};
use disvoice_client_core::admin_tools::tool_specs;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const WAIT: Duration = Duration::from_secs(10);
const KEY: &str = "sk-test-not-a-real-key";

/// Requête reçue par le faux serveur.
#[derive(Debug)]
struct Received {
    head: String,
    body: Value,
}

impl Received {
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case(name)
                .then(|| value.trim().to_owned())
        })
    }
}

/// Faux fournisseur : répond `status` puis le corps en morceaux, une
/// fois par connexion ; rend l'URL de base et les requêtes reçues.
async fn fake(
    status: &'static str,
    pieces: Vec<String>,
) -> (String, mpsc::UnboundedReceiver<Received>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let (sender, received) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let request = answer(socket, status, &pieces).await;
            let _ = sender.send(request);
        }
    });
    (format!("http://{address}"), received)
}

async fn answer(mut socket: TcpStream, status: &str, pieces: &[String]) -> Received {
    let mut data = Vec::new();
    let mut buffer = [0; 4096];
    let head_end = loop {
        let read = socket.read(&mut buffer).await.unwrap();
        data.extend_from_slice(&buffer[..read]);
        if let Some(at) = data.windows(4).position(|window| window == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let head = String::from_utf8_lossy(&data[..head_end]).into_owned();
    let length: usize = head
        .lines()
        .find_map(|line| {
            line.to_ascii_lowercase()
                .strip_prefix("content-length:")
                .map(|v| v.trim().parse().unwrap())
        })
        .unwrap_or(0);
    while data.len() < head_end + length {
        let read = socket.read(&mut buffer).await.unwrap();
        data.extend_from_slice(&buffer[..read]);
    }
    let body = serde_json::from_slice(&data[head_end..head_end + length]).unwrap_or(Value::Null);
    let content_type = if status.starts_with("200") {
        "text/event-stream"
    } else {
        "application/json"
    };
    let response =
        format!("HTTP/1.1 {status}\r\ncontent-type: {content_type}\r\nconnection: close\r\n\r\n");
    socket.write_all(response.as_bytes()).await.unwrap();
    for piece in pieces {
        socket.write_all(piece.as_bytes()).await.unwrap();
        socket.flush().await.unwrap();
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let _ = socket.shutdown().await;
    Received { head, body }
}

fn request() -> LlmRequest {
    LlmRequest {
        system: "consignes".into(),
        messages: vec![LlmMessage::User("alice : expulse bob".into())],
        tools: tool_specs(),
    }
}

/// Événements d'un flux jusqu'à sa fin.
async fn collect(provider: &impl LlmProvider) -> Vec<LlmEvent> {
    let mut stream = provider.stream(request());
    let mut events = Vec::new();
    while let Some(event) = tokio::time::timeout(WAIT, stream.recv()).await.unwrap() {
        let last = matches!(event, LlmEvent::Finished(_) | LlmEvent::Failed(_));
        events.push(event);
        if last {
            break;
        }
    }
    events
}

fn anthropic(url: String, key: Option<&str>) -> AnthropicProvider {
    AnthropicProvider::new(ProviderSettings {
        http: HttpSettings {
            url,
            api_key: key.map(|key| ApiKey::new(key).unwrap()),
        },
        model: "claude-opus-5-5".into(),
        max_tokens: 1024,
    })
    .unwrap()
}

fn openai(url: String, key: Option<&str>) -> OpenAiProvider {
    OpenAiProvider::new(ProviderSettings {
        http: HttpSettings {
            url,
            api_key: key.map(|key| ApiKey::new(key).unwrap()),
        },
        model: "llama3".into(),
        max_tokens: 1024,
    })
    .unwrap()
}

/// Morceaux SSE coupés n'importe où, y compris au milieu d'une ligne.
fn sse(events: &[(Option<&str>, Value)]) -> Vec<String> {
    let text: String = events
        .iter()
        .map(|(name, data)| match name {
            Some(name) => format!("event: {name}\ndata: {data}\n\n"),
            None => format!("data: {data}\n\n"),
        })
        .collect();
    text.into_bytes()
        .chunks(37)
        .map(|chunk| String::from_utf8_lossy(chunk).into_owned())
        .collect()
}

/// Outils déclarés : exactement ceux du MCP (F93).
fn declared(tools: &Value, name_of: impl Fn(&Value) -> &Value) -> Vec<String> {
    tools
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| name_of(tool).as_str().unwrap().to_owned())
        .collect()
}

fn mcp_tools() -> Vec<String> {
    tool_specs()
        .iter()
        .map(|spec| spec.name.as_str().to_owned())
        .collect()
}

#[tokio::test]
async fn anthropic_stream_with_a_tool_call() {
    let pieces = sse(&[
        (
            Some("message_start"),
            json!({"type": "message_start", "message": {"id": "m"}}),
        ),
        (
            Some("content_block_start"),
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "text", "text": ""}}),
        ),
        (
            Some("content_block_delta"),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "text_delta", "text": "J'expulse bob."}}),
        ),
        (
            Some("content_block_stop"),
            json!({"type": "content_block_stop", "index": 0}),
        ),
        (
            Some("content_block_start"),
            json!({"type": "content_block_start", "index": 1, "content_block": {"type": "tool_use", "id": "toolu_9", "name": "kick", "input": {}}}),
        ),
        (
            Some("content_block_delta"),
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "input_json_delta", "partial_json": "{\"user_id\": 7}"}}),
        ),
        (
            Some("content_block_stop"),
            json!({"type": "content_block_stop", "index": 1}),
        ),
        (
            Some("message_delta"),
            json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}}),
        ),
        (Some("message_stop"), json!({"type": "message_stop"})),
    ]);
    let (url, mut received) = fake("200 OK", pieces).await;
    let events = collect(&anthropic(url, Some(KEY))).await;
    assert_eq!(events[0], LlmEvent::Text("J'expulse bob.".into()));
    assert_eq!(
        events[1],
        LlmEvent::ToolUse(ToolUse {
            id: "toolu_9".into(),
            name: "kick".into(),
            arguments: json!({"user_id": 7})
        })
    );
    assert!(matches!(events[2], LlmEvent::Replay(_)));
    assert_eq!(events[3], LlmEvent::Finished(Finish::ToolUse));

    let request = received.recv().await.unwrap();
    assert!(
        request.head.starts_with("POST /v1/messages "),
        "{}",
        request.head
    );
    assert_eq!(request.header("x-api-key").as_deref(), Some(KEY));
    assert_eq!(
        request.header("anthropic-version").as_deref(),
        Some("2026-10-21")
    );
    assert_eq!(request.body["stream"], true);
    assert_eq!(request.body["model"], "claude-opus-5-5");
    assert_eq!(
        declared(&request.body["tools"], |tool| &tool["name"]),
        mcp_tools()
    );
}

#[tokio::test]
async fn openai_stream_with_tool_calls() {
    let mut pieces = sse(&[
        (
            None,
            json!({"choices": [{"index": 0, "delta": {"role": "assistant", "content": "Je "}}]}),
        ),
        (
            None,
            json!({"choices": [{"index": 0, "delta": {"content": "regarde."}}]}),
        ),
        (
            None,
            json!({"choices": [{"index": 0, "delta": {"tool_calls": [{"index": 0, "id": "c1", "type": "function", "function": {"name": "list_users", "arguments": "{}"}}]}}]}),
        ),
        (
            None,
            json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "tool_calls"}]}),
        ),
    ]);
    pieces.push("data: [DONE]\n\n".to_owned());
    let (url, mut received) = fake("200 OK", pieces).await;
    let events = collect(&openai(format!("{url}/v1"), Some(KEY))).await;
    assert_eq!(
        events,
        vec![
            LlmEvent::Text("Je ".into()),
            LlmEvent::Text("regarde.".into()),
            LlmEvent::ToolUse(ToolUse {
                id: "c1".into(),
                name: "list_users".into(),
                arguments: json!({})
            }),
            LlmEvent::Finished(Finish::ToolUse),
        ]
    );
    let request = received.recv().await.unwrap();
    assert!(
        request.head.starts_with("POST /v1/chat/completions "),
        "{}",
        request.head
    );
    assert_eq!(
        request.header("authorization"),
        Some(format!("Bearer {KEY}"))
    );
    assert_eq!(
        declared(&request.body["tools"], |tool| &tool["function"]["name"]),
        mcp_tools()
    );
}

/// Modèle local sans clé : aucun en-tête d'authentification.
#[tokio::test]
async fn openai_without_key_sends_no_authorization() {
    let pieces = vec!["data: {\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n".to_owned()];
    let (url, mut received) = fake("200 OK", pieces).await;
    let events = collect(&openai(url, None)).await;
    assert_eq!(events.last(), Some(&LlmEvent::Finished(Finish::Complete)));
    let request = received.recv().await.unwrap();
    assert_eq!(request.header("authorization"), None);
}

/// 401 et 429, pour les deux formats : erreurs typées, que le bot explique.
#[tokio::test]
async fn unauthorized_and_rate_limited_are_reported() {
    let anthropic_error = json!({"type": "error", "error": {"type": "authentication_error", "message": "invalid x-api-key"}});
    let openai_error = json!({"error": {"message": "Rate limit reached", "type": "requests"}});
    for (status, body, expected) in [
        ("401 Unauthorized", &anthropic_error, LlmError::Unauthorized),
        (
            "429 Too Many Requests",
            &openai_error,
            LlmError::RateLimited,
        ),
    ] {
        let (url, _) = fake(status, vec![body.to_string()]).await;
        let events = collect(&anthropic(url.clone(), Some(KEY))).await;
        assert_eq!(events, vec![LlmEvent::Failed(expected.clone())], "{status}");
        let (url, _) = fake(status, vec![body.to_string()]).await;
        let events = collect(&openai(url, Some(KEY))).await;
        assert_eq!(events, vec![LlmEvent::Failed(expected)], "{status}");
    }
}

#[tokio::test]
async fn other_statuses_keep_the_provider_message() {
    let body = json!({"error": {"message": "model not found"}}).to_string();
    let (url, _) = fake("404 Not Found", vec![body]).await;
    let events = collect(&openai(url, None)).await;
    assert_eq!(
        events,
        vec![LlmEvent::Failed(LlmError::Rejected {
            status: Some(404),
            message: "model not found".into()
        })]
    );
}

#[tokio::test]
async fn unreachable_provider_is_a_network_error() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    let events = collect(&anthropic(url, Some(KEY))).await;
    assert!(
        matches!(events[..], [LlmEvent::Failed(LlmError::Network(_))]),
        "{events:?}"
    );
}
