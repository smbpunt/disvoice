//! HTTP plumbing shared by both providers: rustls client with the
//! embedded certificate roots, request sending, SSE stream reading and
//! translation by the decoder specific to each format.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::HeaderMap;
use tokio::sync::mpsc;

use super::sse::SseParser;
use super::{LlmEvent, emit};
use crate::config::ApiKey;
use crate::errors::LlmError;

/// Maximum wait for the connection to the provider.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Maximum silence between two stream chunks (providers send `ping`s
/// during long thinking).
const READ_TIMEOUT: Duration = Duration::from_secs(120);

/// Maximum amount read of a failing response body.
const ERROR_BODY_BYTES: usize = 8 * 1024;

/// Where and how to reach a provider.
#[derive(Debug, Clone)]
pub struct HttpSettings {
    /// Base URL, without trailing `/`.
    pub url: String,
    /// API key, if the provider requires one.
    pub api_key: Option<ApiKey>,
}

/// Settings of a provider, whatever its format.
#[derive(Debug, Clone)]
pub struct ProviderSettings {
    /// Base URL and key.
    pub http: HttpSettings,
    /// Model, for example `claude-opus-5-5`.
    pub model: String,
    /// Maximum output tokens.
    pub max_tokens: u32,
}

/// Translation of one format's SSE events into bot events.
pub(crate) trait StreamDecoder: Send + 'static {
    /// Events produced by one SSE event.
    fn decode(&mut self, data: &str, event: Option<&str>) -> Vec<LlmEvent>;

    /// End of the HTTP stream: what remains to emit (end or error).
    fn end(&mut self) -> Vec<LlmEvent>;
}

/// HTTP client: rustls with the `ring` provider and the embedded Mozilla
/// roots (`scratch` image, no system store).
pub(crate) fn client() -> Result<reqwest::Client, LlmError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|error| LlmError::Network(format!("TLS : {error}")))?
        .with_root_certificates(roots)
        .with_no_client_auth();
    tls.alpn_protocols = vec![b"http/1.1".to_vec()];
    reqwest::Client::builder()
        .tls_backend_preconfigured(tls)
        .connect_timeout(CONNECT_TIMEOUT)
        .read_timeout(READ_TIMEOUT)
        .build()
        .map_err(|error| LlmError::Network(error.to_string()))
}

/// Sends the request in a task and returns the stream of its events.
pub(crate) fn spawn_stream<D: StreamDecoder>(
    request: reqwest::RequestBuilder,
    decoder: D,
) -> super::LlmStream {
    let (events, stream) = mpsc::channel(super::STREAM_BUFFER);
    tokio::spawn(async move {
        if let Err(error) = run(request, decoder, &events).await {
            emit(&events, LlmEvent::Failed(error)).await;
        }
    });
    stream
}

async fn run<D: StreamDecoder>(
    request: reqwest::RequestBuilder,
    mut decoder: D,
    events: &mpsc::Sender<LlmEvent>,
) -> Result<(), LlmError> {
    let mut response = request.send().await.map_err(network)?;
    let status = response.status();
    if !status.is_success() {
        let body = read_bounded(&mut response).await;
        return Err(LlmError::from_status(status.as_u16(), error_message(&body)));
    }
    let mut parser = SseParser::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        let parsed = parser
            .feed(&chunk)
            .map_err(|error| LlmError::InvalidResponse(error.to_string()))?;
        for sse in parsed {
            for event in decoder.decode(&sse.data, sse.event.as_deref()) {
                if !forward(events, event).await {
                    return Ok(());
                }
            }
        }
    }
    for event in decoder.end() {
        if !forward(events, event).await {
            return Ok(());
        }
    }
    Ok(())
}

/// Forwards an event; false if it must stop (end, error, or reader
/// gone).
async fn forward(events: &mpsc::Sender<LlmEvent>, event: LlmEvent) -> bool {
    let last = matches!(event, LlmEvent::Finished(_) | LlmEvent::Failed(_));
    emit(events, event).await && !last
}

fn network(error: reqwest::Error) -> LlmError {
    // reqwest's text quotes the configured URL, never the headers: the
    // key is not in it.
    LlmError::Network(error.to_string())
}

/// Reads the beginning of a failing response body.
async fn read_bounded(response: &mut reqwest::Response) -> Vec<u8> {
    let mut body = Vec::new();
    while body.len() < ERROR_BODY_BYTES {
        match response.chunk().await {
            Ok(Some(chunk)) => body.extend_from_slice(&chunk),
            Ok(None) | Err(_) => break,
        }
    }
    body.truncate(ERROR_BODY_BYTES);
    body
}

/// Error message of both formats: `{"error": {"message": "..."}}`.
pub(crate) fn error_message(body: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| String::from_utf8_lossy(body).trim().to_owned())
}

/// Common headers; the key is marked sensitive (never logged).
pub(crate) fn json_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    headers
}

/// Secret header value.
pub(crate) fn secret_header(value: &str) -> Result<reqwest::header::HeaderValue, LlmError> {
    let mut header =
        reqwest::header::HeaderValue::from_str(value).map_err(|_| LlmError::Unauthorized)?;
    header.set_sensitive(true);
    Ok(header)
}
