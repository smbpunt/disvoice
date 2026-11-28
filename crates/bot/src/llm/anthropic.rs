//! API Messages d'Anthropic (`POST /v1/messages`, `stream: true`) : corps
//! de la requête et décodage du flux (blocs `text`, `tool_use`, réflexion),
//! en fonctions pures ; l'envoi passe par [`super::http`].

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::http::{self, ProviderSettings, StreamDecoder};
use super::{
    AssistantTurn, Finish, LlmEvent, LlmMessage, LlmProvider, LlmRequest, LlmStream, ToolUse,
    failed,
};
use crate::errors::LlmError;

/// Version de l'API envoyée dans `anthropic-version`.
pub const API_VERSION: &str = "2026-10-21";

/// Fournisseur Anthropic (URL de base `https://api.anthropic.com`).
pub struct AnthropicProvider {
    settings: ProviderSettings,
    client: reqwest::Client,
}

impl AnthropicProvider {
    /// Prépare le client HTTP.
    pub fn new(settings: ProviderSettings) -> Result<Self, LlmError> {
        Ok(Self {
            client: http::client()?,
            settings,
        })
    }
}

impl LlmProvider for AnthropicProvider {
    fn stream(&self, request: LlmRequest) -> LlmStream {
        let settings = &self.settings;
        let mut headers = http::json_headers();
        headers.insert(
            "anthropic-version",
            reqwest::header::HeaderValue::from_static(API_VERSION),
        );
        if let Some(key) = &settings.http.api_key {
            match http::secret_header(key.expose()) {
                Ok(value) => {
                    headers.insert("x-api-key", value);
                }
                Err(error) => return failed(error),
            }
        }
        let body = body(&request, &settings.model, settings.max_tokens);
        let builder = self
            .client
            .post(format!("{}/v1/messages", settings.http.url))
            .headers(headers)
            .body(body.to_string());
        http::spawn_stream(builder, Decoder::default())
    }
}

/// Corps JSON de la requête.
pub(crate) fn body(request: &LlmRequest, model: &str, max_tokens: u32) -> Value {
    let tools: Vec<Value> = request
        .tools
        .iter()
        .map(|spec| {
            json!({
                "name": spec.name.as_str(),
                "description": spec.description,
                "input_schema": spec.input_schema,
            })
        })
        .collect();
    let messages: Vec<Value> = request.messages.iter().map(message).collect();
    json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "system": request.system,
        "tools": tools,
        "messages": messages,
    })
}

fn message(message: &LlmMessage) -> Value {
    match message {
        LlmMessage::User(text) => json!({ "role": "user", "content": text }),
        LlmMessage::Assistant(turn) => json!({ "role": "assistant", "content": content(turn) }),
        LlmMessage::ToolResults(results) => {
            let blocks: Vec<Value> = results
                .iter()
                .map(|result| {
                    json!({
                        "type": "tool_result",
                        "tool_use_id": result.id,
                        "content": result.content,
                        "is_error": result.is_error,
                    })
                })
                .collect();
            json!({ "role": "user", "content": blocks })
        }
    }
}

/// Contenu d'une réponse renvoyée : les blocs reçus tels quels (réflexion
/// signée comprise), sinon reconstruits.
fn content(turn: &AssistantTurn) -> Value {
    if let Some(replay) = &turn.replay {
        return replay.clone();
    }
    let mut blocks = Vec::new();
    if !turn.text.is_empty() {
        blocks.push(json!({ "type": "text", "text": turn.text }));
    }
    for call in &turn.tool_calls {
        blocks.push(json!({
            "type": "tool_use",
            "id": call.id,
            "name": call.name,
            "input": call.arguments,
        }));
    }
    Value::Array(blocks)
}

/// Décodeur du flux : reconstruit chaque bloc de contenu pour pouvoir le
/// renvoyer tel quel.
#[derive(Debug, Default)]
pub(crate) struct Decoder {
    blocks: BTreeMap<u64, Value>,
    partial_json: BTreeMap<u64, String>,
    stop_reason: Option<String>,
    done: bool,
}

impl StreamDecoder for Decoder {
    fn decode(&mut self, data: &str, _event: Option<&str>) -> Vec<LlmEvent> {
        if self.done {
            return Vec::new();
        }
        let Ok(value) = serde_json::from_str::<Value>(data) else {
            return self.fail(format!("événement illisible : {data}"));
        };
        let index = value["index"].as_u64().unwrap_or(0);
        match value["type"].as_str().unwrap_or_default() {
            "content_block_start" => match &value["content_block"] {
                block @ Value::Object(_) => {
                    self.blocks.insert(index, block.clone());
                    Vec::new()
                }
                _ => self.fail(format!("bloc illisible : {data}")),
            },
            "content_block_delta" => self.delta(index, &value["delta"]),
            "content_block_stop" => self.block_done(index),
            "message_delta" => {
                if let Some(reason) = value["delta"]["stop_reason"].as_str() {
                    self.stop_reason = Some(reason.to_owned());
                }
                Vec::new()
            }
            "message_stop" => self.finish(),
            "error" => {
                self.done = true;
                let error = &value["error"];
                let message = error["message"].as_str().unwrap_or_default().to_owned();
                vec![LlmEvent::Failed(LlmError::from_kind(
                    error["type"].as_str().unwrap_or_default(),
                    message,
                ))]
            }
            // `message_start`, `ping` et types à venir.
            _ => Vec::new(),
        }
    }

    fn end(&mut self) -> Vec<LlmEvent> {
        if self.done {
            return Vec::new();
        }
        self.fail("flux interrompu avant la fin de la réponse".to_owned())
    }
}

impl Decoder {
    fn delta(&mut self, index: u64, delta: &Value) -> Vec<LlmEvent> {
        let Some(block) = self.blocks.get_mut(&index) else {
            return Vec::new();
        };
        match delta["type"].as_str().unwrap_or_default() {
            "text_delta" => {
                let text = delta["text"].as_str().unwrap_or_default();
                append(block, "text", text);
                return vec![LlmEvent::Text(text.to_owned())];
            }
            "input_json_delta" => {
                let part = delta["partial_json"].as_str().unwrap_or_default();
                self.partial_json.entry(index).or_default().push_str(part);
            }
            "thinking_delta" => append(
                block,
                "thinking",
                delta["thinking"].as_str().unwrap_or_default(),
            ),
            "signature_delta" => append(
                block,
                "signature",
                delta["signature"].as_str().unwrap_or_default(),
            ),
            // Citations et autres : rien à afficher.
            _ => {}
        }
        Vec::new()
    }

    fn block_done(&mut self, index: u64) -> Vec<LlmEvent> {
        let Some(block) = self.blocks.get_mut(&index) else {
            return Vec::new();
        };
        if block["type"] != "tool_use" {
            return Vec::new();
        }
        let raw = self.partial_json.remove(&index).unwrap_or_default();
        // Arguments illisibles : passés tels quels, l'outil les refusera
        // et le dira au modèle.
        let arguments = match raw.trim() {
            "" => Value::Object(Map::new()),
            text => serde_json::from_str(text).unwrap_or(Value::String(raw.clone())),
        };
        block["input"] = arguments.clone();
        vec![LlmEvent::ToolUse(ToolUse {
            id: block["id"].as_str().unwrap_or_default().to_owned(),
            name: block["name"].as_str().unwrap_or_default().to_owned(),
            arguments,
        })]
    }

    fn finish(&mut self) -> Vec<LlmEvent> {
        self.done = true;
        let finish = match self.stop_reason.as_deref() {
            Some("tool_use") => Finish::ToolUse,
            Some("max_tokens") => Finish::Truncated,
            Some("refusal") => Finish::Refused,
            _ => Finish::Complete,
        };
        let blocks = std::mem::take(&mut self.blocks).into_values().collect();
        vec![
            LlmEvent::Replay(Value::Array(blocks)),
            LlmEvent::Finished(finish),
        ]
    }

    fn fail(&mut self, detail: String) -> Vec<LlmEvent> {
        self.done = true;
        vec![LlmEvent::Failed(LlmError::InvalidResponse(detail))]
    }
}

fn append(block: &mut Value, field: &str, text: &str) {
    let current = block[field].as_str().unwrap_or_default();
    block[field] = Value::String(format!("{current}{text}"));
}

#[cfg(test)]
mod tests;
