//! Plomberie HTTP commune aux deux fournisseurs : client rustls avec les
//! racines de certificats embarquées, envoi de la requête, lecture du flux
//! SSE et traduction par le décodeur propre à chaque format.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header::HeaderMap;
use tokio::sync::mpsc;

use super::sse::SseParser;
use super::{LlmEvent, emit};
use crate::config::ApiKey;
use crate::errors::LlmError;

/// Attente maximale de la connexion au fournisseur.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// Silence maximal entre deux morceaux du flux (les fournisseurs envoient
/// des `ping` pendant les longues réflexions).
const READ_TIMEOUT: Duration = Duration::from_secs(120);

/// Corps d'une réponse en échec lu au plus.
const ERROR_BODY_BYTES: usize = 8 * 1024;

/// Où et comment joindre un fournisseur.
#[derive(Debug, Clone)]
pub struct HttpSettings {
    /// URL de base, sans `/` final.
    pub url: String,
    /// Clé API, si le fournisseur en demande une.
    pub api_key: Option<ApiKey>,
}

/// Réglages d'un fournisseur, quel que soit son format.
#[derive(Debug, Clone)]
pub struct ProviderSettings {
    /// URL de base et clé.
    pub http: HttpSettings,
    /// Modèle, par exemple `claude-opus-5-5`.
    pub model: String,
    /// Jetons de sortie au plus.
    pub max_tokens: u32,
}

/// Traduction des événements SSE d'un format en événements du bot.
pub(crate) trait StreamDecoder: Send + 'static {
    /// Événements produits par un événement SSE.
    fn decode(&mut self, data: &str, event: Option<&str>) -> Vec<LlmEvent>;

    /// Fin du flux HTTP : ce qui reste à émettre (fin ou erreur).
    fn end(&mut self) -> Vec<LlmEvent>;
}

/// Client HTTP : rustls avec le fournisseur `ring` et les racines de
/// Mozilla embarquées (image `scratch`, sans magasin du système).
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

/// Envoie la requête dans une tâche et rend le flux de ses événements.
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

/// Transmet un événement ; faux s'il faut s'arrêter (fin, erreur, ou
/// lecteur parti).
async fn forward(events: &mpsc::Sender<LlmEvent>, event: LlmEvent) -> bool {
    let last = matches!(event, LlmEvent::Finished(_) | LlmEvent::Failed(_));
    emit(events, event).await && !last
}

fn network(error: reqwest::Error) -> LlmError {
    // Le texte de reqwest cite l'URL de la configuration, jamais les
    // en-têtes : la clé n'y figure pas.
    LlmError::Network(error.to_string())
}

/// Lit le début du corps d'une réponse en échec.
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

/// Message d'erreur des deux formats : `{"error": {"message": "…"}}`.
pub(crate) fn error_message(body: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|value| value["error"]["message"].as_str().map(str::to_owned))
        .unwrap_or_else(|| String::from_utf8_lossy(body).trim().to_owned())
}

/// En-têtes communs ; la clé est marquée sensible (jamais journalisée).
pub(crate) fn json_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(
        reqwest::header::CONTENT_TYPE,
        reqwest::header::HeaderValue::from_static("application/json"),
    );
    headers
}

/// Valeur d'en-tête secrète.
pub(crate) fn secret_header(value: &str) -> Result<reqwest::header::HeaderValue, LlmError> {
    let mut header =
        reqwest::header::HeaderValue::from_str(value).map_err(|_| LlmError::Unauthorized)?;
    header.set_sensitive(true);
    Ok(header)
}
