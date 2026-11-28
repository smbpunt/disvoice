//! Fournisseur scénarisé, pour les tests : chaque requête reçoit le
//! scénario suivant (texte, appels d'outils, fin ou erreur, avec des
//! pauses), et chaque requête reçue est transmise au test. Les scénarios
//! peuvent être ajoutés pendant que le bot tourne ([`Scenario::push`]).

use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde_json::Value;
use tokio::sync::mpsc;

use super::{Finish, LlmEvent, LlmProvider, LlmRequest, LlmStream, ToolUse, emit};
use crate::errors::LlmError;

/// Étape d'un scénario.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Émet cet événement.
    Event(LlmEvent),
    /// Attend avant l'étape suivante.
    Pause(Duration),
}

impl Step {
    /// Morceau de texte.
    pub fn text(text: &str) -> Self {
        Step::Event(LlmEvent::Text(text.to_owned()))
    }

    /// Appel d'outil.
    pub fn tool(id: &str, name: &str, arguments: Value) -> Self {
        Step::Event(LlmEvent::ToolUse(ToolUse {
            id: id.to_owned(),
            name: name.to_owned(),
            arguments,
        }))
    }

    /// Fin de la réponse.
    pub fn finish(finish: Finish) -> Self {
        Step::Event(LlmEvent::Finished(finish))
    }

    /// Erreur du fournisseur.
    pub fn fail(error: LlmError) -> Self {
        Step::Event(LlmEvent::Failed(error))
    }
}

/// Côté test : scénarios à jouer et requêtes reçues.
pub struct Scenario {
    scripts: mpsc::UnboundedSender<Vec<Step>>,
    requests: mpsc::UnboundedReceiver<LlmRequest>,
}

impl Scenario {
    /// Ajoute le scénario de la prochaine requête.
    pub fn push(&self, script: Vec<Step>) {
        // Le fournisseur a pu être arrêté avec le bot : rien à jouer.
        let _ = self.scripts.send(script);
    }

    /// Requêtes reçues depuis le dernier appel.
    pub fn received(&mut self) -> Vec<LlmRequest> {
        std::iter::from_fn(|| self.requests.try_recv().ok()).collect()
    }
}

/// Fournisseur qui joue les scénarios, un par requête, dans l'ordre ; une
/// requête sans scénario échoue.
pub struct ScriptedProvider {
    // `stream` prend `&self` : la file des scénarios est sous verrou.
    scripts: Mutex<mpsc::UnboundedReceiver<Vec<Step>>>,
    requests: mpsc::UnboundedSender<LlmRequest>,
}

impl ScriptedProvider {
    /// Fournisseur et son pilote.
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
        // Le test a pu cesser d'écouter : la requête est jouée quand même.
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
