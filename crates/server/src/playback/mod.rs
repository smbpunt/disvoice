//! Music and videos of the voice channels (F514 to F549): one queue per
//! channel, its clock held by the server, who controls it, the rights and the
//! settings (F541, F542, F546), and the notes left in the chat (F539, F540).
//! A video is launched by its link (F515); the music comes later.
//!
//! - `model`, `entry`, `clock` and `reports`: rules of the queue of a channel, pure.
//! - `channels`: the queues of all of them and the seats, pure.
//! - `task`: owns them, tells what changes; `handle`: the way to it.
//! - `requests`, `launch`, `allowed`: what reaches it.
//! - `start`, `launches`, `youtube`: from the request to the title of a video.

mod admin;
mod allowed;
mod channels;
mod clock;
mod entry;
mod handle;
mod launch;
mod launches;
mod model;
pub(crate) mod notes;
mod reports;
mod requests;
pub(crate) mod settings;
mod start;
mod task;
mod youtube;

use disvoice_protocol::{ErrorCode, PlaybackRequest, RequestId};

pub(crate) use admin::{Switch, publish};
pub(crate) use allowed::stop_unallowed;
pub(crate) use handle::PlaybackHandle;
pub(crate) use launch::renamed;
pub(crate) use launches::{Launches, spawn as spawn_launches};
pub(crate) use task::spawn;
pub(crate) use youtube::Youtube;

use crate::net::Context;
use crate::net::dispatch::Caller;

/// Handles a request of protocol 14. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request_id: RequestId,
    request: PlaybackRequest,
) -> Result<(), ErrorCode> {
    match request {
        PlaybackRequest::ControlPlayback { entry_id, action } => {
            requests::control(context, caller, entry_id, action).await
        }
        PlaybackRequest::SetPlaybackVolume { channel_id, volume } => {
            requests::set_volume(context, caller, channel_id, volume).await
        }
        PlaybackRequest::ClearPlaybackQueue { channel_id } => {
            requests::clear(context, caller, channel_id).await
        }
        PlaybackRequest::StopPlayback { channel_id } => {
            requests::stop(context, caller, channel_id).await
        }
        PlaybackRequest::WatchPlayback { entry_id } => {
            requests::watch(context, caller, entry_id).await
        }
        PlaybackRequest::UnwatchPlayback { entry_id } => {
            requests::unwatch(context, caller, entry_id).await
        }
        PlaybackRequest::ReportPlayback { entry_id, report } => {
            requests::report(context, caller, entry_id, report).await
        }
        PlaybackRequest::FetchPlayback { channel_id } => {
            requests::fetch(context, caller, channel_id).await
        }
        PlaybackRequest::SetChannelPlayback { channel_id, policy } => {
            crate::layout::set_playback(context, caller, channel_id, policy).await
        }
        PlaybackRequest::SetPlaybackEnabled { state } => {
            admin::set_enabled(context, caller, state).await
        }
        PlaybackRequest::GetPlaybackStatus => admin::get_status(context, caller).await,
        PlaybackRequest::StartPlayback {
            text_channel_id,
            media,
            target,
        } => {
            start::start(
                context,
                caller,
                request_id,
                text_channel_id,
                (media, target),
            )
            .await
        }
        // What is searched does not matter yet (T220).
        PlaybackRequest::SearchPlayback { text: _ } => {
            start::search(context, caller, request_id).await
        }
    }
}
