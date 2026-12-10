//! LLM providers: a trait ([`LlmProvider`]) and three implementations,
//! the Anthropic Messages API, any OpenAI Chat Completions compatible API,
//! and a scripted provider for tests.
//!
//! The bot talks to providers in a neutral format ([`LlmRequest`]) and
//! receives a stream of events ([`LlmEvent`]): text, tool call, end or
//! error. Each provider translates to its own format.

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

/// Pending events per stream: the bot reads them as they come.
pub(crate) const STREAM_BUFFER: usize = 64;

/// An LLM provider.
pub trait LlmProvider: Send + Sync + 'static {
    /// Starts a request; its events arrive on the returned stream, which
    /// ends with [`LlmEvent::Finished`] or [`LlmEvent::Failed`].
    fn stream(&self, request: LlmRequest) -> LlmStream;
}

/// Event stream of a request.
pub type LlmStream = mpsc::Receiver<LlmEvent>;

/// Request, in a neutral format.
#[derive(Debug, Clone, PartialEq)]
pub struct LlmRequest {
    /// Bot instructions.
    pub system: String,
    /// Conversation, oldest to newest; starts with a user
    /// message.
    pub messages: Vec<LlmMessage>,
    /// Tools offered: those of the MCP, taken from `admin_tools::tool_specs()`.
    pub tools: Vec<ToolSpec>,
}

/// Conversation message.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmMessage {
    /// Admin messages (nickname at the start of each message).
    User(String),
    /// Model reply.
    Assistant(AssistantTurn),
    /// Results of the tools called by the previous reply.
    ToolResults(Vec<ToolResult>),
}

/// Model reply, to be sent back unchanged in the rest of an exchange.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AssistantTurn {
    /// Text written.
    pub text: String,
    /// Tools called.
    pub tool_calls: Vec<ToolUse>,
    /// Raw provider-specific content (Anthropic's signed thinking
    /// blocks), sent back unchanged if present.
    pub replay: Option<Value>,
}

/// Tool call requested by the model.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolUse {
    /// Call identifier, repeated in its result.
    pub id: String,
    /// Tool name.
    pub name: String,
    /// JSON arguments (an object).
    pub arguments: Value,
}

/// Result of a tool call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolResult {
    /// Call it answers.
    pub id: String,
    /// Text returned to the model.
    pub content: String,
    /// Was the tool refused?
    pub is_error: bool,
}

/// Stream event.
#[derive(Debug, Clone, PartialEq)]
pub enum LlmEvent {
    /// Piece of reply text.
    Text(String),
    /// Complete tool call.
    ToolUse(ToolUse),
    /// Raw content of the reply, to be sent back as is (Anthropic).
    Replay(Value),
    /// End of the reply.
    Finished(Finish),
    /// The request failed.
    Failed(LlmError),
}

/// Reason a reply ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Finish {
    /// Reply complete.
    Complete,
    /// The model waits for the result of its tool calls.
    ToolUse,
    /// Cut by the token limit.
    Truncated,
    /// The model refused to answer.
    Refused,
}

/// Stream reduced to an error.
pub(crate) fn failed(error: LlmError) -> LlmStream {
    let (events, stream) = mpsc::channel(1);
    // The channel is new and empty: sending cannot fail.
    let _ = events.try_send(LlmEvent::Failed(error));
    stream
}

/// Sends an event; false if the reader abandoned the stream.
pub(crate) async fn emit(events: &mpsc::Sender<LlmEvent>, event: LlmEvent) -> bool {
    events.send(event).await.is_ok()
}
