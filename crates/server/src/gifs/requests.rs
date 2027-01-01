//! Requests of the GIF library received on the WebSocket (F250 to F252).
//! A disabled library refuses to list, send and import; whoever manages it may
//! still rename and remove. Nothing is broadcast when its content changes:
//! the client asks for a page again when it opens the tab.

use disvoice_protocol::{
    ErrorCode, FetchGifs, GifId, GifLibraryState, GifPage, ImportGif, RenameGif, RequestId,
    SendGif, ServerMessage,
};

use super::admin::{self, LibraryAdmin, Presence};
use super::intake::{GifEntry, file_name};
use super::{catalog, rules};
use crate::administration::LimitsWriter;
use crate::chat::StoredGif;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights;
use crate::server_info::{LayoutStore, SettingsStore};
use crate::storage::SqliteStore;

/// Is the library enabled now (F252)?
pub(crate) async fn library_state(context: &Context) -> Result<GifLibraryState, ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(settings.gif_library)
}

/// The library must be enabled.
async fn require_enabled(context: &Context) -> Result<(), ErrorCode> {
    Ok(rules::require_enabled(library_state(context).await?)?)
}

/// `fetch_gifs`: a page of GIFs, for who may browse them, to the caller alone,
/// right after the `ack` (F250).
pub(crate) async fn fetch(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: FetchGifs,
) -> Result<(), ErrorCode> {
    require_enabled(context).await?;
    let browse = |db: &mut SqliteStore, viewer| {
        let channels = db.channels_now().map_err(internal)?;
        rights::authorize_gif_browsing(viewer, &channels).map_err(ErrorCode::from)
    };
    context.run_as(caller, browse).await?;
    let page = catalog::page(&context.gifs, request.query, request.cursor).await?;
    let message = ServerMessage::Gifs(GifPage {
        request_id,
        items: page.items,
        next: page.next,
    });
    context
        .hub
        .send_to(caller.user_id, message)
        .await
        .map_err(internal)
}

/// `send_gif`: the GIF goes in the channel as the file of a message
/// without text, with the rights and quotas of any file (F250).
pub(crate) async fn send(
    context: &Context,
    caller: Caller,
    request: SendGif,
) -> Result<(), ErrorCode> {
    require_enabled(context).await?;
    let gif = catalog::pick(&context.gifs, request.gif_id).await?;
    let name = file_name(&gif.item.name).ok_or(ErrorCode::Internal)?;
    let stored = StoredGif {
        name,
        entry: GifEntry::from(gif),
    };
    let (channel, reply_to) = (request.channel_id, request.reply_to);
    crate::chat::send_gif(context, caller, channel, stored, reply_to).await
}

/// `import_gif` (F251, F598): library enabled (read in the transaction of
/// the import); the upload enters the library, then what it leaves
/// unreferenced is erased.
pub(crate) async fn import(
    context: &Context,
    caller: Caller,
    request: ImportGif,
) -> Result<(), ErrorCode> {
    let (session, now) = (caller.session(), context.clock.now());
    context
        .run_if(caller.user_id, rights::authorize_gifs, move |store| {
            admin::import(store, (session, now), &request)
        })
        .await?;
    crate::files::collect(context).await;
    Ok(())
}

/// `not_found` for a GIF that is not in the library.
fn found(presence: Presence) -> Result<(), ErrorCode> {
    match presence {
        Presence::Found => Ok(()),
        Presence::Missing => Err(ErrorCode::NotFound),
    }
}

/// `rename_gif` (F251, F598): library enabled or not.
pub(crate) async fn rename(
    context: &Context,
    caller: Caller,
    request: RenameGif,
) -> Result<(), ErrorCode> {
    let renamed = context
        .run_if(caller.user_id, rights::authorize_gifs, move |store| {
            store.rename_gif(&request.gif_id, &request.name)
        })
        .await?;
    found(renamed)
}

/// `remove_gif` (F251, F252): library enabled or not. The messages
/// that carry it keep their file; its contents are erased if nothing else
/// references them.
pub(crate) async fn remove(
    context: &Context,
    caller: Caller,
    gif_id: GifId,
) -> Result<(), ErrorCode> {
    let removed = context
        .run_if(caller.user_id, rights::authorize_gifs, move |store| {
            store.remove_gif(&gif_id)
        })
        .await?;
    found(removed)?;
    crate::files::collect(context).await;
    Ok(())
}

/// `set_gif_library` (F252): admins; `gif_library_changed` to everyone.
pub(crate) async fn set_state(
    context: &Context,
    caller: Caller,
    state: GifLibraryState,
) -> Result<(), ErrorCode> {
    context
        .run_if(
            caller.user_id,
            rights::authorize_gif_library,
            move |store| store.set_gif_library(state),
        )
        .await?;
    let message = ServerMessage::GifLibraryChanged { state };
    context
        .hub
        .broadcast(Scope::Everyone, message)
        .await
        .map_err(internal)
}
