//! Decoder and request body of Chat Completions, without network.

use disvoice_client_core::admin_tools::tool_specs;
use serde_json::{Value, json};

use super::*;
use crate::llm::{AssistantTurn, ToolResult};

fn chunk(delta: Value, finish: Option<&str>) -> String {
    json!({"choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}).to_string()
}

/// Text as it streams, tool calls assembled by index and returned at the
/// end, `[DONE]` terminates.
#[test]
fn text_and_tool_calls_are_decoded() {
    let mut decoder = Decoder::default();
    let mut events = Vec::new();
    for data in [
        chunk(json!({"role": "assistant", "content": ""}), None),
        chunk(json!({"content": "Je bannis."}), None),
        chunk(
            json!({"tool_calls": [{"index": 0, "id": "call_a", "type": "function",
                                       "function": {"name": "ban", "arguments": ""}}]}),
            None,
        ),
        chunk(
            json!({"tool_calls": [{"index": 0, "function": {"arguments": "{\"user_id\""}}]}),
            None,
        ),
        chunk(
            json!({"tool_calls": [{"index": 0, "function": {"arguments": ": 3}"}}]}),
            None,
        ),
        chunk(
            json!({"tool_calls": [{"index": 1, "id": "call_b", "function": {"name": "list_users"}}]}),
            None,
        ),
        chunk(json!({}), Some("tool_calls")),
        "[DONE]".to_owned(),
    ] {
        events.extend(decoder.decode(&data, None));
    }
    assert_eq!(
        events,
        vec![
            LlmEvent::Text("Je bannis.".into()),
            LlmEvent::ToolUse(ToolUse {
                id: "call_a".into(),
                name: "ban".into(),
                arguments: json!({"user_id": 3}),
            }),
            LlmEvent::ToolUse(ToolUse {
                id: "call_b".into(),
                name: "list_users".into(),
                arguments: json!({}),
            }),
            LlmEvent::Finished(Finish::ToolUse),
        ]
    );
}

#[test]
fn stream_without_done_ends_on_its_finish_reason() {
    let mut decoder = Decoder::default();
    decoder.decode(&chunk(json!({"content": "ok"}), Some("length")), None);
    assert_eq!(decoder.end(), vec![LlmEvent::Finished(Finish::Truncated)]);
    let mut decoder = Decoder::default();
    decoder.decode(&chunk(json!({"content": "o"}), None), None);
    assert!(matches!(
        decoder.end()[..],
        [LlmEvent::Failed(LlmError::InvalidResponse(_))]
    ));
}

#[test]
fn error_in_the_stream_is_a_failure() {
    let mut decoder = Decoder::default();
    let error = json!({"error": {"message": "quota", "code": 429}}).to_string();
    assert_eq!(
        decoder.decode(&error, None),
        vec![LlmEvent::Failed(LlmError::RateLimited)]
    );
}

/// Instructions as a system message, tools as functions, calls and results
/// in the expected format.
#[test]
fn body_declares_the_tools_and_the_exchange() {
    let request = LlmRequest {
        system: "consignes".into(),
        messages: vec![
            LlmMessage::User("alice : qui est là ?".into()),
            LlmMessage::Assistant(AssistantTurn {
                text: String::new(),
                tool_calls: vec![ToolUse {
                    id: "c1".into(),
                    name: "list_users".into(),
                    arguments: json!({}),
                }],
                replay: None,
            }),
            LlmMessage::ToolResults(vec![ToolResult {
                id: "c1".into(),
                content: "2 connectés".into(),
                is_error: false,
            }]),
        ],
        tools: tool_specs(),
    };
    let body = body(&request, "llama3", 512);
    assert_eq!(
        body["messages"][0],
        json!({"role": "system", "content": "consignes"})
    );
    assert_eq!(
        body["messages"][2]["tool_calls"][0]["function"]["arguments"],
        "{}"
    );
    assert_eq!(
        body["messages"][3],
        json!({"role": "tool", "tool_call_id": "c1", "content": "2 connectés"})
    );
    let specs = tool_specs();
    let tools = body["tools"].as_array().unwrap();
    assert_eq!(tools.len(), specs.len());
    for (tool, spec) in tools.iter().zip(&specs) {
        assert_eq!(tool["type"], "function");
        assert_eq!(tool["function"]["name"], spec.name.as_str());
        assert_eq!(
            tool["function"]["parameters"],
            Value::Object(spec.input_schema.clone())
        );
    }
}
