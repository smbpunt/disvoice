//! Scripted provider, for tests: each request gets the next scenario
//! (text, tool calls, end or error, with pauses), and each received
//! request is passed on to the test. Scenarios can be added while the bot
//! runs ([`Scenario::push`]).

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc;

use super::{Finish, LlmEvent, LlmProvider, LlmRequest, LlmStream, ToolUse, emit};
use crate::errors::LlmError;

/// Step of a scenario.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Emits this event.
    Event(LlmEvent),
    /// Waits before the next step.
    Pause(Duration),
}

impl Step {
    /// Piece of text.
    pub fn text(text: &str) -> Self {
        Step::Event(LlmEvent::Text(text.to_owned()))
    }

    /// Tool call.
    pub fn tool(id: &str, name: &str, arguments: Value) -> Self {
        Step::Event(LlmEvent::ToolUse(ToolUse {
            id: id.to_owned(),
            name: name.to_owned(),
            arguments,
        }))
    }

    /// End of the reply.
    pub fn finish(finish: Finish) -> Self {
        Step::Event(LlmEvent::Finished(finish))
    }

    /// Provider error.
    pub fn fail(error: LlmError) -> Self {
        Step::Event(LlmEvent::Failed(error))
    }
}

/// Test side: scenarios to play and requests received.
pub struct Scenario {
    scripts: mpsc::UnboundedSender<Vec<Step>>,
    requests: mpsc::UnboundedReceiver<LlmRequest>,
}

impl Scenario {
    /// Adds the scenario of the next request.
    pub fn push(&self, script: Vec<Step>) {
        // The provider may have stopped with the bot: nothing to play.
        let _ = self.scripts.send(script);
    }

    /// Requests received since the last call.
    pub fn received(&mut self) -> Vec<LlmRequest> {
        std::iter::from_fn(|| self.requests.try_recv().ok()).collect()
    }
}

/// Provider that plays scenarios, one per request, in order; a request
/// without a scenario fails.
pub struct ScriptedProvider {
    // `stream` takes `&self`: the scenario queue is behind a lock.
    scripts: Mutex<mpsc::UnboundedReceiver<Vec<Step>>>,
    requests: mpsc::UnboundedSender<LlmRequest>,
}

impl ScriptedProvider {
    /// Provider and its driver.
    pub fn new() -> (Self, Scenario) {
        let (scripts, script_queue) = mpsc::unbounded_channel();
        let (requests, received) = mpsc::unbounded_channel();
        let provider = Self {
            scripts: Mutex::new(script_queue),
            requests,
        };
        let scenario = Scenario {
            scripts,
            requests: received,
        };
        (provider, scenario)
    }
}

impl LlmProvider for ScriptedProvider {
    fn stream(&self, request: LlmRequest) -> LlmStream {
        // The test may have stopped listening: the request is played anyway.
        let _ = self.requests.send(request);
        let script = self
            .scripts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .try_recv()
            .unwrap_or_else(|_| {
                vec![Step::fail(LlmError::InvalidResponse(
                    "scénario épuisé".to_owned(),
                ))]
            });
        let (events, stream) = mpsc::channel(super::STREAM_BUFFER);
        tokio::spawn(async move {
            for step in script {
                match step {
                    Step::Event(event) => {
                        if !emit(&events, event).await {
                            return;
                        }
                    }
                    Step::Pause(delay) => tokio::time::sleep(delay).await,
                }
            }
        });
        stream
    }
}
