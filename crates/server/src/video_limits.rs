//! Limits of the videos (F125, F470, F472, F473): the request of an admin,
//! and what follows any change, by a request or by a configuration.

use disvoice_protocol::{ErrorCode, ServerMessage, VideoEvent, VideoLimits};

use crate::administration::LimitsWriter;
use crate::hub::Scope;
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::server_info::SettingsStore;
use crate::storage::StoreError;
use crate::voice::requests::current_role;

/// `set_video_limits`: stores, then applies and tells everyone. The limits
/// already set change nothing and tell nobody.
pub(crate) async fn set(
    context: &Context,
    caller: Caller,
    limits: VideoLimits,
) -> Result<(), ErrorCode> {
    // Role from the registry: a very recent demotion already counts.
    let role = current_role(context, caller).await?;
    authorize(role, Action::ManageServer)?;
    let changed = context
        .database
        .call(move |store| {
            if store.server_settings()?.video == limits {
                return Ok::<_, StoreError>(false);
            }
            store.set_video_limits(limits)?;
            Ok(true)
        })
        .await
        .map_err(internal)?
        .map_err(internal)?;
    if changed {
        publish(context, limits).await?;
    }
    Ok(())
}

/// After `written` was stored, gives the limits stored now to the relay,
/// then tells everyone with `video_limits_changed`: both in the same turn,
/// so that the relay holds the limits last announced (F474). If they cannot
/// be read again, `written` is used rather than nothing.
pub(crate) async fn publish(context: &Context, written: VideoLimits) -> Result<(), ErrorCode> {
    let read = async { Ok(current(context).await.unwrap_or(written)) };
    let send = async |limits| {
        context.voice.set_video_limits(limits).await?;
        let changed = ServerMessage::Video(VideoEvent::VideoLimitsChanged { limits });
        let sent = context.hub.broadcast(Scope::Everyone, changed);
        sent.await.map_err(internal)
    };
    context.announcements.in_turn(read, send).await
}

/// Limits stored now.
async fn current(context: &Context) -> Result<VideoLimits, ErrorCode> {
    let settings = context
        .database
        .call(|store| store.server_settings())
        .await
        .map_err(internal)?
        .map_err(internal)?;
    Ok(settings.video)
}
