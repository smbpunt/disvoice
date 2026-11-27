//! Catégories et canaux (F10, F11, F13, F26 côté stockage) : réservés aux
//! admins, chaque changement diffuse la disposition complète à tous.

mod plan;
mod request;
mod store;

use disvoice_protocol::{ClientMessage, ErrorCode, ServerMessage};

use plan::LayoutEdit;
pub(crate) use store::{CategoryWriter, ChannelDraft, ChannelWriter};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use store::{EditError, apply};

/// Traite un message de disposition reçu par `dispatch`.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    message: ClientMessage,
) -> Result<(), ErrorCode> {
    // `dispatch` n'aiguille ici que les messages de disposition.
    let edit = LayoutEdit::from_message(message)
        .ok_or_else(|| internal("message hors disposition aiguillé vers layout"))?;
    self::edit(context, caller, edit).await
}

/// Applique une modification demandée par `caller` puis diffuse la
/// nouvelle disposition (`layout_changed`).
///
/// Les participants d'un canal vocal supprimé le quittent (`voice_left`).
async fn edit(context: &Context, caller: Caller, edit: LayoutEdit) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageChannels)?;
    let deleted = if let LayoutEdit::DeleteChannel { channel_id } = &edit {
        Some(*channel_id)
    } else {
        None
    };
    let default_bitrate = context.config.default_bitrate;
    let layout = context
        .database
        .call(move |store| apply(store, edit, default_bitrate))
        .await
        .map_err(internal)?
        .map_err(|error| match error {
            EditError::Refused(refused) => ErrorCode::from(refused),
            EditError::Store(error) => internal(error),
        })?;
    if let Some(channel_id) = deleted {
        context
            .voice
            .clear_channel(channel_id)
            .await
            .map_err(internal)?;
    }
    let message = ServerMessage::LayoutChanged {
        categories: layout.categories,
        channels: layout.channels,
    };
    context.hub.broadcast(message).await.map_err(internal)
}
