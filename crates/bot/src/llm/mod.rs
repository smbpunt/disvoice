//! Fournisseurs LLM : un trait ([`LlmProvider`]) et trois implémentations,
//! l'API Messages d'Anthropic, toute API compatible Chat Completions
//! d'OpenAI, et un fournisseur scénarisé pour les tests.
//!
//! Le bot parle aux fournisseurs dans un format neutre ([`LlmRequest`]) et
//! reçoit un flux d'événements ([`LlmEvent`]) : texte, appel d'outil, fin
//! ou erreur. Chaque fournisseur traduit dans son propre format.

mod anthropic;
mod http;
mod openai;
pub mod scripted;
pub mod sse;

use disvoice_client_core::admin_tools::ToolSpec;
use serde_json::Value;
use tokio::sync::mpsc;

pub use anthropic::AnthropicProvider;
pub use http::{HttpSettings, ProviderSettings};
pub use openai::OpenAiProvider;

use crate::errors::LlmError;

/// Événements en attente par flux : le bot les lit au fil de l'eau.
pub(crate) const STREAM_BUFFER: usize = 64;

/// Un fournisseur LLM.
pub trait LlmProvider: Send + Sync + 'static {
    /// Lance une requête ; ses événements arrivent sur le flux rendu, qui
    /// se termine par [`LlmEvent::Finished`] ou [`LlmEvent::Failed`].
    fn stream(&self, request: LlmRequest) -> LlmStream;
}

/// Flux d'événements d'une requête.
pub type LlmStream = mpsc::Receiver<LlmEvent>;

/// Requête, dans un format neutre.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmRequest {
    /// Consignes du bot.
    pub system: String,
    /// Conversation, du plus ancien au plus récent ; commence par un
    /// message de l'utilisateur.
    pub messages: Vec<LlmMessage>,
    /// Outils offerts : ceux du MCP, tirés de `admin_tools::tool_specs()`.
    pub tools: Vec<ToolSpec>,
}

/// Message de la conversation.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmMessage {
    /// Messages des admins (pseudo en tête de chaque message).
    User(String),
    /// Réponse du modèle.
    Assistant(AssistantTurn),
    /// Résultats des outils appelés par la réponse précédente.
    ToolResults(Vec<ToolResult>),
}

/// Réponse du modèle, à renvoyer telle quelle dans la suite d'un échange.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AssistantTurn {
    /// Texte écrit.
    pub text: String,
    /// Outils appelés.
    pub tool_calls: Vec<ToolUse>,
    /// Contenu brut propre au fournisseur (blocs de réflexion signés
    /// d'Anthropic), renvoyé sans changement s'il est présent.
    pub replay: Option<Value>,
}

/// Appel d'outil demandé par le modèle.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolUse {
    /// Identifiant de l'appel, repris dans son résultat.
    pub id: String,
    /// Nom de l'outil.
    pub name: String,
    /// Arguments JSON (un objet).
    pub arguments: Value,
}

/// Résultat d'un appel d'outil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    /// Appel auquel il répond.
    pub id: String,
    /// Texte rendu au modèle.
    pub content: String,
    /// L'outil a-t-il été refusé ?
    pub is_error: bool,
}

/// Événement d'un flux.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmEvent {
    /// Morceau de texte de la réponse.
    Text(String),
    /// Appel d'outil complet.
    ToolUse(ToolUse),
    /// Contenu brut de la réponse, à renvoyer tel quel (Anthropic).
    Replay(Value),
    /// Fin de la réponse.
    Finished(Finish),
    /// La requête a échoué.
    Failed(LlmError),
}

/// Raison de la fin d'une réponse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// Réponse terminée.
    Complete,
    /// Le modèle attend le résultat de ses appels d'outils.
    ToolUse,
    /// Coupée par la limite de jetons.
    Truncated,
    /// Le modèle a refusé de répondre.
    Refused,
}

/// Flux réduit à une erreur.
pub(crate) fn failed(error: LlmError) -> LlmStream {
    let (events, stream) = mpsc::channel(1);
    // Le canal est neuf et vide : l'envoi ne peut pas échouer.
    let _ = events.try_send(LlmEvent::Failed(error));
    stream
}

/// Envoie un événement ; faux si le lecteur a abandonné le flux.
pub(crate) async fn emit(events: &mpsc::Sender<LlmEvent>, event: LlmEvent) -> bool {
    events.send(event).await.is_ok()
}
