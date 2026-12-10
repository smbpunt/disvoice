//! Sending the user's actions to the application engine.

use disvoice_client_core::app::Intent;
use gpui::{App, ClickEvent, Window};
use tokio::sync::mpsc::UnboundedSender;

/// Sender of actions; never blocks.
#[derive(Clone)]
pub(crate) struct Intents(UnboundedSender<Intent>);

impl Intents {
    pub(crate) fn new(sender: UnboundedSender<Intent>) -> Self {
        Self(sender)
    }

    /// Forwards an action.
    pub(crate) fn send(&self, intent: Intent) {
        if self.0.send(intent).is_err() {
            tracing::error!("application engine stopped: action lost");
        }
    }

    /// Click handler that forwards `intent`.
    pub(crate) fn on_click(
        &self,
        intent: Intent,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let intents = self.clone();
        move |_, _, _| intents.send(intent.clone())
    }

    /// Click handler that forwards `intent` without the click
    /// reaching the element that contains the button.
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
