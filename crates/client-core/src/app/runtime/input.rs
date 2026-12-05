//! Écoute de la touche de push-to-talk et des raccourcis (F101, F103,
//! F145) : le modèle dit quoi suivre, ce module le confie à l'écoute du
//! système, qui écrit l'état de la touche dans le [`KeyState`] lu par la
//! chaîne audio et transmet les appuis sur les raccourcis au moteur.
//! Couche fine autour d'une [`InputListener`].

use tokio::sync::mpsc;

use crate::app::model::WatchRequest;
use crate::audio::{InputError, InputListener, KeyState};
use crate::input::{InputSink, Refusals, ShortcutAction};

/// Écoute, démarrée seulement quand le modèle le demande.
pub(super) struct InputDriver {
    /// Écoute du système ; aucune là où elle n'existe pas.
    listener: Option<Box<dyn InputListener>>,
    key: KeyState,
    sink: InputSink,
    hits: mpsc::UnboundedReceiver<ShortcutAction>,
    /// Dernière demande essayée, et son issue. Une demande refusée, même
    /// en partie, n'est retentée qu'à une nouvelle saisie (autre tentative)
    /// ou si ce qu'elle suit change.
    current: Option<(WatchRequest, Outcome)>,
}

/// Issue d'une écoute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    /// Tout est suivi.
    Watched,
    /// Au moins une ligne a été refusée.
    Refused,
}

impl InputDriver {
    pub(super) fn new(listener: Option<Box<dyn InputListener>>) -> Self {
        let key = KeyState::new();
        let (sink, hits) = InputSink::new(key.clone());
        Self {
            listener,
            key,
            sink,
            hits,
            current: None,
        }
    }

    /// État de la touche, à donner à la chaîne audio.
    pub(super) fn key(&self) -> KeyState {
        self.key.clone()
    }

    /// Prochain appui sur un raccourci suivi.
    pub(super) async fn next_hit(&mut self) -> Option<ShortcutAction> {
        self.hits.recv().await
    }

    /// Suit ce qui est demandé (ou plus rien) ; rend les refus d'une
    /// nouvelle écoute, s'il y en a eu une.
    pub(super) fn reconcile(&mut self, wanted: Option<&WatchRequest>) -> Option<Refusals> {
        let Some(request) = wanted else {
            self.stop();
            return None;
        };
        if let Some((current, outcome)) = &self.current
            && current.list == request.list
            && (*outcome == Outcome::Watched || current.attempt == request.attempt)
        {
            return None;
        }
        self.stop();
        let refusals = match self.listener.as_mut() {
            Some(listener) => listener.watch(&request.list, self.sink.clone()),
            None => request
                .list
                .lines()
                .map(|line| (line, InputError::Unavailable))
                .collect(),
        };
        let outcome = if refusals.is_empty() {
            Outcome::Watched
        } else {
            Outcome::Refused
        };
        self.current = Some((request.clone(), outcome));
        Some(refusals)
    }

    /// Arrête l'écoute, puis écrit « relâché » partout et oublie les appuis
    /// en attente : dans cet ordre, un appui tardif de l'ancienne écoute ne
    /// peut ni laisser la touche enfoncée ni basculer le micro.
    fn stop(&mut self) {
        if self.current.take().is_some()
            && let Some(listener) = self.listener.as_mut()
        {
            listener.unwatch();
        }
        self.sink.release_all();
        while self.hits.try_recv().is_ok() {}
    }
}

#[cfg(test)]
mod tests;
