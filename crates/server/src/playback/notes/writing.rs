//! The only task that writes the notes, one after the other, in the order the
//! queues ask for them: a note is there before what corrects it, and the notes
//! of a channel are in the order of what it played. The playback task never
//! waits for it, nor for the database.

use std::collections::HashMap;
use std::sync::Weak;

use disvoice_protocol::{ChatMessage, MessageId, PlaybackEntryId, PlaybackNote, PlaybackOutcome};
use tokio::sync::mpsc;

use super::{NoteDraft, NoteOrder, NoteOrigin, corrected, write};
use crate::chat::broadcast_chat;
use crate::hub::ChatEvent;
use crate::net::Context;
use crate::playback::handle::Deck;
use crate::storage::StoreError;

/// Where the playback task sends what there is to write. Unbounded, since it
/// must not wait: an entry gives two orders at most, and the launches of a
/// member are limited (F519).
pub(in crate::playback) struct Notes(mpsc::UnboundedSender<(Deck, NoteOrder)>);

impl Notes {
    /// Writes this once what was ordered before is written.
    pub(in crate::playback) fn order(&self, deck: Deck, order: NoteOrder) {
        // Gone: the server is stopping.
        let _ = self.0.send((deck, order));
    }
}

/// Starts the task, which ends with the playback task; `context` is only
/// borrowed for the time of an order.
pub(in crate::playback) fn spawn(context: Weak<Context>) -> Notes {
    let (orders, mut ordered) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        let mut last = Last::default();
        while let Some((deck, order)) = ordered.recv().await {
            // Gone: the server is stopping.
            let Some(context) = context.upgrade() else {
                break;
            };
            last.run(&context, deck, order).await;
        }
    });
    Notes(orders)
}

/// The last note left by an entry of each queue, the only one that can still be
/// corrected.
#[derive(Debug, Default)]
struct Last(HashMap<Deck, (PlaybackEntryId, MessageId)>);

impl Last {
    async fn run(&mut self, context: &Context, deck: Deck, order: NoteOrder) {
        match order {
            NoteOrder::Leave {
                launch,
                origin,
                note,
            } => {
                let alone = match &note {
                    PlaybackNote::Entry(_) => true,
                    // Never corrected, and what plays may still be.
                    PlaybackNote::Playlist(_) => false,
                };
                let Some(id) = leave(context, origin, note).await else {
                    return;
                };
                if alone {
                    self.0.insert(deck, (launch, id));
                }
                // Playback stopped: so is the server.
                let _ = context.playback.noted(launch, id);
            }
            NoteOrder::Correct { entry_id, outcome } => match self.0.get(&deck) {
                Some((entry, id)) if *entry == entry_id => correct(context, *id, outcome).await,
                // It left none.
                Some(_) | None => {}
            },
        }
    }
}

/// Leaves a note in the chat, then sends it to those who read the channel; its
/// message. No note if the person can no longer write there (F539).
async fn leave(context: &Context, origin: NoteOrigin, note: PlaybackNote) -> Option<MessageId> {
    let draft = NoteDraft {
        channel_id: origin.text_channel,
        author_id: origin.requester,
        note,
        created_at: context.clock.now(),
    };
    let written = context.database.call(move |db| write(db, &draft)).await;
    let message = logged(written)?;
    let id = message.id;
    tell(context, ChatEvent::Created, message).await;
    Some(id)
}

/// Says in the note `id` what became of its entry, then sends it again to its
/// readers. Deleted since, it stays so (F539).
async fn correct(context: &Context, id: MessageId, outcome: PlaybackOutcome) {
    let correct = context.database.call(move |db| corrected(db, id, outcome));
    if let Some(message) = logged(correct.await) {
        tell(context, ChatEvent::Edited, message).await;
    }
}

/// The message written, if there is one. A failure is logged: it never stops
/// what plays.
fn logged(
    written: Result<Result<Option<ChatMessage>, StoreError>, StoreError>,
) -> Option<ChatMessage> {
    match written.and_then(|written| written) {
        Ok(message) => message,
        Err(error) => {
            tracing::warn!("note of a playback not written: {error}");
            None
        }
    }
}

async fn tell(context: &Context, event: ChatEvent, message: ChatMessage) {
    if let Err(error) = broadcast_chat(context, event, message).await {
        tracing::warn!("note of a playback not sent: {error:?}");
    }
}
