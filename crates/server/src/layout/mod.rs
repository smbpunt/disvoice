//! Catégories et canaux (F10, F11, F13, F26, F53, F73 côté stockage) :
//! réservés aux admins, chaque changement diffuse à chaque session la
//! disposition qu'elle voit.

mod plan;
mod request;
mod store;

use disvoice_protocol::{ClientMessage, ErrorCode};

use plan::LayoutEdit;
pub(crate) use store::{Applied, CategoryWriter, ChannelDraft, ChannelWriter};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::server_info::SettingsStore;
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
/// nouvelle disposition (`layout_changed`, filtré par session).
///
/// Les participants d'un canal vocal supprimé, ou devenu réservé pour les
/// membres, le quittent d'abord (`voice_left`) ; les membres qui gagnent un
/// canal rendu à tous reçoivent `view_refreshed` (F75).
async fn edit(context: &Context, caller: Caller, edit: LayoutEdit) -> Result<(), ErrorCode> {
    authorize(caller.role, Action::ManageChannels)?;
    let revisions = context.layout_revisions.clone();
    // Numérotée dans le thread de la base : l'ordre des numéros est celui
    // des écritures, et le registre ignore une disposition périmée.
    let (applied, revision) = context
        .database
        .call(move |store| {
            // Débit par défaut lu en base : il change à chaud.
            let default_bitrate = store.server_settings()?.default_bitrate;
            let applied = apply(store, edit, default_bitrate)?;
            Ok::<_, EditError>((applied, revisions.next()))
        })
        .await
        .map_err(internal)?
        .map_err(|error| match error {
            EditError::Refused(refused) => ErrorCode::from(refused),
            EditError::Store(error) => internal(error),
        })?;
    crate::view::publish_layout(context, applied, revision).await
}
