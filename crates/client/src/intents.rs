//! Envoi des actions de l'utilisateur au moteur de l'application.

use disvoice_client_core::app::Intent;
use gpui::{App, ClickEvent, Window};
use tokio::sync::mpsc::UnboundedSender;

/// Expéditeur des actions ; ne bloque jamais.
#[derive(Clone)]
pub(crate) struct Intents(UnboundedSender<Intent>);

impl Intents {
    pub(crate) fn new(sender: UnboundedSender<Intent>) -> Self {
        Self(sender)
    }

    /// Transmet une action.
    pub(crate) fn send(&self, intent: Intent) {
        if self.0.send(intent).is_err() {
            tracing::error!("moteur de l'application arrêté : action perdue");
        }
    }

    /// Gestionnaire de clic qui transmet `intent`.
    pub(crate) fn on_click(
        &self,
        intent: Intent,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |_, _, _| intents.send(intent.clone())
    }

    /// Gestionnaire de clic qui transmet `intent` sans que le clic
    /// n'atteigne l'élément qui contient le bouton.
    pub(crate) fn on_click_here(
        &self,
        intent: Intent,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |_, _, cx| {
            cx.stop_propagation();
            intents.send(intent.clone());
        }
    }
}
