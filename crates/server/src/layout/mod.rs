//! Categories and channels (F10, F11, F13, F26, F53, F73 storage side):
//! for whoever manages the channels, their settings for the admins (F599); each
//! change broadcasts to each session the
//! layout it sees.

mod plan;
mod request;
mod store;

use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, FilePolicy, PlaybackPolicy, Retention, SharePolicy,
};

pub(crate) use plan::LayoutEdit;
use plan::LayoutError;
pub(crate) use store::{Applied, CategoryWriter, ChannelDraft, ChannelWriter, apply};

use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{authorize, visible_layout};
use crate::server_info::{LayoutStore, SettingsStore};
use store::EditError;

/// Handles a layout message received by `dispatch`.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    message: ClientMessage,
) -> Result<(), ErrorCode> {
    // `dispatch` routes only layout messages here.
    let edit = LayoutEdit::from_message(message)
        .ok_or_else(|| internal("non-layout message routed to layout"))?;
    self::edit(context, caller, edit).await
}

/// `set_channel_files` (F236): admin only, applied live like the other
/// settings of a channel.
pub(crate) async fn set_files(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    files: FilePolicy,
) -> Result<(), ErrorCode> {
    self::edit(
        context,
        caller,
        LayoutEdit::SetChannelFiles { channel_id, files },
    )
    .await
}

/// `set_channel_webcam` (F469): admin only; the webcams that the new right
/// no longer allows stop.
pub(crate) async fn set_webcam(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    webcam: SharePolicy,
) -> Result<(), ErrorCode> {
    let edit = LayoutEdit::SetChannelWebcam { channel_id, webcam };
    self::edit(context, caller, edit).await
}

/// `set_channel_playback` (F541): admin only, apart from the rights to share
/// and to send a webcam.
pub(crate) async fn set_playback(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    playback: PlaybackPolicy,
) -> Result<(), ErrorCode> {
    let edit = LayoutEdit::SetChannelPlayback {
        channel_id,
        playback,
    };
    self::edit(context, caller, edit).await
}

/// `set_channel_retention` (F258): admin only; the new retention is applied
/// right away, after the new layout is broadcast.
pub(crate) async fn set_retention(
    context: &Context,
    caller: Caller,
    channel_id: ChannelId,
    (keep_files, keep_messages): (Retention, Retention),
) -> Result<(), ErrorCode> {
    let edit = LayoutEdit::SetChannelRetention {
        channel_id,
        keep_files,
        keep_messages,
    };
    self::edit(context, caller, edit).await?;
    context.retention.request();
    Ok(())
}

impl From<LayoutError> for ErrorCode {
    fn from(error: LayoutError) -> Self {
        match error {
            LayoutError::NotFound => ErrorCode::NotFound,
            LayoutError::NotVoice | LayoutError::HoldsHidden => ErrorCode::InvalidState,
        }
    }
}

impl From<EditError> for ErrorCode {
    fn from(error: EditError) -> Self {
        match error {
            EditError::Refused(refused) => refused.into(),
            EditError::Store(error) => error.into(),
        }
    }
}

/// Applies a change requested by `caller`. The write publishes the new rights
/// (`storage::publication`): `layout_changed` filtered by session, then the
/// participants of a deleted voice channel, or one that became reserved for
/// members, leave it (`voice_left`). The members who gain a channel opened to
/// everyone receive `view_refreshed` (F75).
async fn edit(context: &Context, caller: Caller, edit: LayoutEdit) -> Result<(), ErrorCode> {
    let (by, action) = (caller.user_id, edit.action());
    let manages = move |powers| authorize(powers, action);
    let applied = context
        .run_if(by, manages, move |store| {
            // What one does not see does not exist (F599), whatever the edit.
            let layout = store.layout()?;
            let seen = visible_layout(store.viewer_now(by, None)?, &layout);
            let edit = edit.on_whole(&layout, &seen).map_err(EditError::Refused)?;
            // Default bitrate read from the database: it changes live.
            let default_bitrate = store.server_settings()?.default_bitrate;
            apply(store, edit, default_bitrate)
        })
        .await?;
    crate::view::follow_layout(context, applied, &[]).await
}
