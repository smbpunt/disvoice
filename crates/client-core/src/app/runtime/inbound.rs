//! Interface actions on their way to the engine loop. The loop may be busy
//! when an action arrives (device being opened, settings being written,
//! server being removed): an action that can close the microphone is
//! announced here, in a task of its own, so that the gate closes at once
//! (F447). The loop then handles the action, tells the audio chain, and
//! only receives the ticket that ends the announcement afterwards.

use tokio::sync::mpsc;

use crate::app::intent::{DesktopIntent, Intent};
use crate::audio::Activation;
use crate::cut::{CutRequests, CutTicket};
use crate::desktop::TrayAction;

/// What the loop receives from the interface.
pub(super) enum Inbound {
    /// A user action.
    Intent(Intent),
    /// The previous action, which could close the microphone, is settled:
    /// received by the loop, thus after its effects.
    Settled(CutTicket),
}

/// Passes on the interface actions, announcing the cuts; ends with the
/// interface or the engine.
pub(super) async fn forward(
    mut intents: mpsc::UnboundedReceiver<Intent>,
    cuts: CutRequests,
    engine: mpsc::UnboundedSender<Inbound>,
) {
    loop {
        let intent = tokio::select! {
            intent = intents.recv() => intent,
            // The interface must learn at once that nobody answers any more.
            () = engine.closed() => None,
        };
        let Some(intent) = intent else {
            return;
        };
        let ticket = may_close_the_microphone(&intent).then(|| cuts.announce());
        if engine.send(Inbound::Intent(intent)).is_err() {
            return;
        }
        if let Some(ticket) = ticket
            && engine.send(Inbound::Settled(ticket)).is_err()
        {
            return;
        }
    }
}

/// Can this action close the microphone? The model alone knows the result:
/// a toggle that reopens it only keeps it closed until it is handled.
fn may_close_the_microphone(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::ToggleMic
            | Intent::ToggleDeafen
            | Intent::SetActivation(Activation::PushToTalk)
            | Intent::StartMicTest
            | Intent::Desktop(DesktopIntent::Tray(
                TrayAction::ToggleMic | TrayAction::ToggleDeafen
            ))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F447: the cut is announced before the loop reads the action, and ends
    /// only once it asks for what follows; other actions announce nothing.
    #[tokio::test]
    async fn an_action_that_may_close_the_microphone_is_announced_until_settled() {
        let closing = [
            Intent::ToggleMic,
            Intent::ToggleDeafen,
            Intent::SetActivation(Activation::PushToTalk),
            Intent::StartMicTest,
            Intent::Desktop(DesktopIntent::Tray(TrayAction::ToggleMic)),
            Intent::Desktop(DesktopIntent::Tray(TrayAction::ToggleDeafen)),
        ];
        let cuts = CutRequests::default();
        let (interface, intents) = mpsc::unbounded_channel();
        let (engine, mut inbound) = mpsc::unbounded_channel();
        let task = tokio::spawn(forward(intents, cuts.clone(), engine));

        interface.send(Intent::LeaveVoice).unwrap();
        assert!(matches!(inbound.recv().await, Some(Inbound::Intent(_))));
        assert!(!cuts.pending());
        for intent in closing {
            interface.send(intent).unwrap();
            assert!(matches!(inbound.recv().await, Some(Inbound::Intent(_))));
            assert!(cuts.pending(), "action read, not settled");
            let Some(Inbound::Settled(ticket)) = inbound.recv().await else {
                panic!("end of the announcement expected");
            };
            drop(ticket);
            assert!(!cuts.pending());
        }
        drop(interface);
        task.await.unwrap();
    }

    /// The engine stopped, the interface knows it without having to send a
    /// first action for nothing.
    #[tokio::test]
    async fn the_interface_learns_that_the_engine_has_stopped() {
        let (interface, intents) = mpsc::unbounded_channel();
        let (engine, inbound) = mpsc::unbounded_channel();
        let task = tokio::spawn(forward(intents, CutRequests::default(), engine));
        drop(inbound);
        task.await.unwrap();
        assert!(interface.send(Intent::LeaveVoice).is_err());
    }
}
