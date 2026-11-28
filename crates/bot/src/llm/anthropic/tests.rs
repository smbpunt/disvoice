//! Décodeur et corps de requête de l'API Messages, sans réseau.

use disvoice_client_core::admin_tools::tool_specs;
use serde_json::{Value, json};

use super::*;
use crate::llm::ToolResult;

fn decode_all(decoder: &mut Decoder, events: &[Value]) -> Vec<LlmEvent> {
    events
        .iter()
        .flat_map(|event| decoder.decode(&event.to_string(), None))
        .collect()
}

/// Réflexion signée, texte puis appel d'outil en morceaux : le texte sort
/// au fil de l'eau, l'appel à la fin de son bloc, et tous les blocs sont
/// gardés pour être renvoyés tels quels.
#[test]
fn text_thinking_and_tool_use_are_decoded() {
    let mut decoder = Decoder::default();
    let events = decode_all(
        &mut decoder,
        &[
            json!({"type": "message_start", "message": {"id": "msg_1"}}),
            json!({"type": "content_block_start", "index": 0, "content_block": {"type": "thinking", "thinking": ""}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "thinking_delta", "thinking": "hmm"}}),
            json!({"type": "content_block_delta", "index": 0, "delta": {"type": "signature_delta", "signature": "sig"}}),
            json!({"type": "content_block_stop", "index": 0}),
            json!({"type": "content_block_start", "index": 1, "content_block": {"type": "text", "text": ""}}),
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "Je lis "}}),
            json!({"type": "ping"}),
            json!({"type": "content_block_delta", "index": 1, "delta": {"type": "text_delta", "text": "la config."}}),
            json!({"type": "content_block_stop", "index": 1}),
            json!({"type": "content_block_start", "index": 2, "content_block": {"type": "tool_use", "id": "toolu_1", "name": "kick", "input": {}}}),
            json!({"type": "content_block_delta", "index": 2, "delta": {"type": "input_json_delta", "partial_json": "{\"user_"}}),
            json!({"type": "content_block_delta", "index": 2, "delta": {"type": "input_json_delta", "partial_json": "id\": 4}"}}),
            json!({"type": "content_block_stop", "index": 2}),
            json!({"type": "message_delta", "delta": {"stop_reason": "tool_use"}}),
            json!({"type": "message_stop"}),
        ],
    );
    assert_eq!(events[0], LlmEvent::Text("Je lis ".into()));
    assert_eq!(events[1], LlmEvent::Text("la config.".into()));
    assert_eq!(
        events[2],
        LlmEvent::ToolUse(ToolUse {
            id: "toolu_1".into(),
            name: "kick".into(),
            arguments: json!({"user_id": 4}),
        })
    );
    let LlmEvent::Replay(Value::Array(blocks)) = &events[3] else {
        panic!("{events:?}");
    };
    assert_eq!(
        blocks[0],
        json!({"type": "thinking", "thinking": "hmm", "signature": "sig"})
    );
    assert_eq!(blocks[1]["text"], "Je lis la config.");
    assert_eq!(blocks[2]["input"], json!({"user_id": 4}));
    assert_eq!(events[4], LlmEvent::Finished(Finish::ToolUse));
    assert!(decoder.end().is_empty(), "déjà fini");
}

#[test]
fn errors_and_cut_streams_are_failures() {
    let mut decoder = Decoder::default();
    let error =
        json!({"type": "error", "error": {"type": "overloaded_error", "message": "Overloaded"}});
    assert_eq!(
        decoder.decode(&error.to_string(), Some("error")),
        vec![LlmEvent::Failed(LlmError::Overloaded)]
    );
    let mut decoder = Decoder::default();
    decoder.decode(&json!({"type": "message_start"}).to_string(), None);
    assert!(matches!(
        decoder.end()[..],
        [LlmEvent::Failed(LlmError::InvalidResponse(_))]
    ));
    let mut decoder = Decoder::default();
    assert!(matches!(
        decoder.decode("pas du json", None)[..],
        [LlmEvent::Failed(LlmError::InvalidResponse(_))]
    ));
}

#[test]
fn stop_reasons_are_mapped() {
    for (reason, finish) in [
        ("end_turn", Finish::Complete),
        ("max_tokens", Finish::Truncated),
        ("refusal", Finish::Refused),
    ] {
        let mut decoder = Decoder::default();
        decoder.decode(
            &json!({"type": "message_delta", "delta": {"stop_reason": reason}}).to_string(),
            None,
        );
        let events = decoder.decode(&json!({"type": "message_stop"}).to_string(), None);
        assert_eq!(events.last(), Some(&LlmEvent::Finished(finish)), "{reason}");
    }
}

/// Outils déclarés avec leur schéma, réponses renvoyées telles quelles,
/// résultats d'outils dans un message utilisateur.
#[test]
fn body_declares_the_tools_and_replays_the_turn() {
    let replay = json!([{"type": "thinking", "thinking": "", "signature": "s"},
                        {"type": "tool_use", "id": "t1", "name": "read_config", "input": {}}]);
    let request = LlmRequest {
        system: "consignes".into(),
        messages: vec![
            LlmMessage::User("alice : lis".into()),
            LlmMessage::Assistant(AssistantTurn {
                replay: Some(replay.clone()),
                ..AssistantTurn::default()
            }),
            LlmMessage::ToolResults(vec![ToolResult {
                id: "t1".into(),
                content: "toml".into(),
                is_error: false,
            }]),
        ],
        tools: tool_specs(),
    };
    let body = body(&request, "claude-opus-5-5", 1000);
    assert_eq!(body["model"], "claude-opus-5-5");
    assert_eq!(body["stream"], true);
    assert_eq!(body["system"], "consignes");
    let specs = tool_specs();
    let tools = body["tools"].as_array().unwrap();
    assert_eq!(tools.len(), specs.len());
    for (tool, spec) in tools.iter().zip(&specs) {
        assert_eq!(tool["name"], spec.name.as_str());
        assert_eq!(
            tool["input_schema"],
            Value::Object(spec.input_schema.clone())
        );
    }
    assert_eq!(body["messages"][1]["content"], replay);
    assert_eq!(body["messages"][2]["content"][0]["type"], "tool_result");
    assert_eq!(body["messages"][2]["content"][0]["tool_use_id"], "t1");
}
