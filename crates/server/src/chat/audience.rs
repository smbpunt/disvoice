//! Who receives an event of the chat: the sessions that can read the
//! message in a channel (scopes `Scope::Message` and `Scope::Chat`), or the
//! participants of a conversation who have it in their list, from their
//! floor (F316, F325). Every event of the chat goes through here, cleanup
//! included: a conversation never reaches the scopes of the registry, which
//! know only the layout. While its kind is disabled (F340), a conversation
//! reaches nobody, the retention included.

use disvoice_protocol::{ChannelId, ChatMessage, ErrorCode, MessageId, ServerMessage};

use super::place::{ChannelLookup, ChatPlace};
use super::run;
use crate::hub::{ChatEvent, Delivery, Scope};
use crate::net::{Context, internal};
use crate::rights::direct::{self, Seat};
use crate::server_info::SettingsStore;

/// Readers of a place of chat.
enum Audience {
    /// A channel of the layout: the registry filters by its policies.
    Channel,
    /// A conversation and its participants.
    Conversation(Vec<Seat>),
    /// A place that no longer exists: nobody.
    Nobody,
}

/// What an event is about.
#[derive(Debug, Clone, Copy)]
pub(crate) enum About {
    /// One message: those who can read it.
    Message(MessageId),
    /// Several messages, up to this one (`history_reset`): those who read
    /// the chat of the channel; in a conversation, the participants who
    /// could read this one, not those who arrived after (F320).
    Through(MessageId),
}

/// Audience of `channel`, read on the database thread. A conversation
/// whose kind the server disables reaches nobody.
async fn audience(context: &Context, channel: ChannelId) -> Result<Audience, ErrorCode> {
    run(context, move |db| {
        Ok(match db.chat_place(channel)? {
            Some(ChatPlace::Conversation(kind)) => {
                let features = db.server_settings()?.direct;
                match direct::enabled(features, kind) {
                    Ok(()) => Audience::Conversation(db.seats(channel)?),
                    Err(_) => Audience::Nobody,
                }
            }
            Some(ChatPlace::Channel(_)) => Audience::Channel,
            None => Audience::Nobody,
        })
    })
    .await
}

/// Broadcasts a created or edited message to those who can read it (F35,
/// F213).
pub(crate) async fn broadcast_chat(
    context: &Context,
    event: ChatEvent,
    message: ChatMessage,
) -> Result<(), ErrorCode> {
    let sent = match audience(context, message.channel_id).await? {
        Audience::Channel => context.hub.broadcast_chat(event, message).await,
        Audience::Conversation(seats) => {
            let readers = crate::direct::readers(&seats, Some(message.id));
            let delivery = Delivery::Chat(event, message);
            context.hub.deliver(readers, delivery).await
        }
        Audience::Nobody => Ok(()),
    };
    sent.map_err(internal)
}

/// Broadcasts an event of place `channel` to those who can read what it is
/// `about`.
pub(crate) async fn broadcast(
    context: &Context,
    channel: ChannelId,
    about: About,
    message: ServerMessage,
) -> Result<(), ErrorCode> {
    let sent = match audience(context, channel).await? {
        Audience::Channel => {
            let scope = match about {
                About::Message(id) => Scope::Message { channel, id },
                About::Through(_) => Scope::Chat(channel),
            };
            context.hub.broadcast(scope, message).await
        }
        Audience::Conversation(seats) => {
            let (About::Message(id) | About::Through(id)) = about;
            let readers = crate::direct::readers(&seats, Some(id));
            context.hub.deliver(readers, Delivery::Event(message)).await
        }
        Audience::Nobody => Ok(()),
    };
    sent.map_err(internal)
}
