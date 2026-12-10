//! OpenAI Chat Completions compatible API (`POST /chat/completions`,
//! `stream: true`): OpenAI, Mistral, Ollama and other local models.
//! Request body and stream decoding as pure functions; sending goes
//! through [`super::http`].

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

use super::http::{self, ProviderSettings, StreamDecoder};
use super::{Finish, LlmEvent, LlmMessage, LlmProvider, LlmRequest, LlmStream, ToolUse, failed};
use crate::errors::LlmError;

/// OpenAI compatible provider (base URL `https://api.openai.com/v1`,
/// `http://localhost:11434/v1`...; key optional for a local model).
pub struct OpenAiProvider {
    settings: ProviderSettings,
    client: reqwest::Client,
}

impl OpenAiProvider {
    /// Prepares the HTTP client.
    pub fn new(settings: ProviderSettings) -> Result<Self, LlmError> {
        Ok(Self {
            client: http::client()?,
            settings,
        })
    }
}

impl LlmProvider for OpenAiProvider {
    fn stream(&self, request: LlmRequest) -> LlmStream {
        let settings = &self.settings;
        let mut headers = http::json_headers();
        if let Some(key) = &settings.http.api_key {
            match http::secret_header(&format!("Bearer {}", key.expose())) {
                Ok(value) => {
                    headers.insert(reqwest::header::AUTHORIZATION, value);
                }
                Err(error) => return failed(error),
            }
        }
        let body = body(&request, &settings.model, settings.max_tokens);
        let builder = self
            .client
            .post(format!("{}/chat/completions", settings.http.url))
            .headers(headers)
            .body(body.to_string());
        http::spawn_stream(builder, Decoder::default())
    }
}

/// JSON body of the request. `max_tokens` rather than
/// `max_completion_tokens`: it is the field all compatible APIs
/// (Mistral, Ollama) understand.
pub(crate) fn body(request: &LlmRequest, model: &str, max_tokens: u32) -> Value {
    let tools: Vec<Value> = request
        .tools
        .iter()
        .map(|spec| {
            json!({
                "type": "function",
                "function": {
                    "name": spec.name.as_str(),
                    "description": spec.description,
                    "parameters": spec.input_schema,
                },
            })
        })
        .collect();
    let mut messages = vec![json!({ "role": "system", "content": request.system })];
    for message in &request.messages {
        push_message(&mut messages, message);
    }
    json!({
        "model": model,
        "max_tokens": max_tokens,
        "stream": true,
        "tools": tools,
        "messages": messages,
    })
}

fn push_message(messages: &mut Vec<Value>, message: &LlmMessage) {
    match message {
        LlmMessage::User(text) => messages.push(json!({ "role": "user", "content": text })),
        LlmMessage::Assistant(turn) => {
            let mut value = json!({ "role": "assistant", "content": turn.text });
            if !turn.tool_calls.is_empty() {
                let calls: Vec<Value> = turn
                    .tool_calls
                    .iter()
                    .map(|call| {
                        json!({
                            "id": call.id,
                            "type": "function",
                            "function": { "name": call.name, "arguments": call.arguments.to_string() },
                        })
                    })
                    .collect();
                value["tool_calls"] = Value::Array(calls);
            }
            messages.push(value);
        }
        LlmMessage::ToolResults(results) => {
            for result in results {
                messages.push(json!({
                    "role": "tool",
                    "tool_call_id": result.id,
                    "content": result.content,
                }));
            }
        }
    }
}

/// Tool call being received.
#[derive(Debug, Default)]
struct PartialCall {
    id: String,
    name: String,
    arguments: String,
}

/// Stream decoder: text as it comes, tool calls assembled by index and
/// returned at the end.
#[derive(Debug, Default)]
pub(crate) struct Decoder {
    calls: BTreeMap<u64, PartialCall>,
    finish_reason: Option<String>,
    done: bool,
}

impl StreamDecoder for Decoder {
    fn decode(&mut self, data: &str, _event: Option<&str>) -> Vec<LlmEvent> {
        if self.done {
            return Vec::new();
        }
        if data.trim() == "[DONE]" {
            return self.finish();
        }
        let Ok(chunk) = serde_json::from_str::<Value>(data) else {
            return self.fail(LlmError::InvalidResponse(format!(
                "morceau illisible : {data}"
            )));
        };
        if let Some(message) = chunk["error"]["message"].as_str() {
            let status = chunk["error"]["code"]
                .as_u64()
                .and_then(|code| u16::try_from(code).ok());
            let error = match status {
                Some(status) => LlmError::from_status(status, message.to_owned()),
                None => LlmError::Rejected {
                    status: None,
                    message: message.to_owned(),
                },
            };
            return self.fail(error);
        }
        let mut events = Vec::new();
        for choice in chunk["choices"].as_array().into_iter().flatten() {
            if let Some(text) = choice["delta"]["content"].as_str()
                && !text.is_empty()
            {
                events.push(LlmEvent::Text(text.to_owned()));
            }
            for call in choice["delta"]["tool_calls"]
                .as_array()
                .into_iter()
                .flatten()
            {
                self.call_delta(call);
            }
            if let Some(reason) = choice["finish_reason"].as_str() {
                self.finish_reason = Some(reason.to_owned());
            }
        }
        events
    }

    fn end(&mut self) -> Vec<LlmEvent> {
        match (self.done, &self.finish_reason) {
            (true, _) => Vec::new(),
            // Some compatible servers do not send `[DONE]`.
            (false, Some(_)) => self.finish(),
            (false, None) => self.fail(LlmError::InvalidResponse(
                "flux interrompu avant la fin de la réponse".to_owned(),
            )),
        }
    }
}

impl Decoder {
    fn call_delta(&mut self, call: &Value) {
        let index = call["index"].as_u64().unwrap_or(0);
        let partial = self.calls.entry(index).or_default();
        if let Some(id) = call["id"].as_str() {
            partial.id = id.to_owned();
        }
        if let Some(name) = call["function"]["name"].as_str() {
            partial.name.push_str(name);
        }
        if let Some(arguments) = call["function"]["arguments"].as_str() {
            partial.arguments.push_str(arguments);
        }
    }

    fn finish(&mut self) -> Vec<LlmEvent> {
        self.done = true;
        let mut events: Vec<LlmEvent> = std::mem::take(&mut self.calls)
            .into_iter()
            .map(|(index, call)| LlmEvent::ToolUse(tool_use(index, call)))
            .collect();
        let finish = match self.finish_reason.as_deref() {
            Some("tool_calls" | "function_call") => Finish::ToolUse,
            Some("length") => Finish::Truncated,
            Some("content_filter") => Finish::Refused,
            _ => Finish::Complete,
        };
        events.push(LlmEvent::Finished(finish));
        events
    }

    fn fail(&mut self, error: LlmError) -> Vec<LlmEvent> {
        self.done = true;
        vec![LlmEvent::Failed(error)]
    }
}

fn tool_use(index: u64, call: PartialCall) -> ToolUse {
    // Unreadable arguments: passed as is, the tool will refuse them and
    // tell the model.
    let arguments = match call.arguments.trim() {
        "" => Value::Object(Map::new()),
        text => serde_json::from_str(text).unwrap_or(Value::String(call.arguments.clone())),
    };
    let id = if call.id.is_empty() {
        format!("call_{index}")
    } else {
        call.id
    };
    ToolUse {
        id,
        name: call.name,
        arguments,
    }
}

#[cfg(test)]
mod tests;
