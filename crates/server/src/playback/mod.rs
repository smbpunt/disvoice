//! Music and videos of the voice channels (F514 to F549): one queue per
//! channel, its clock held by the server, who controls it, the rights and the
//! settings (F541, F542, F546), and the notes left in the chat (F539, F540).
//! Launching by a link and the music come later.
//!
//! - `model`, `entry`, `clock` and `reports`: rules of the queue of a channel, pure.
//! - `channels`: the queues of all of them and the seats, pure.
//! - `task`: owns them, tells what changes; `handle`: the way to it.
//! - `requests`, `launch`, `allowed`: what reaches it.

mod admin;
mod allowed;
mod channels;
mod clock;
mod entry;
mod handle;
mod launch;
mod model;
pub(crate) mod notes;
mod reports;
mod requests;
pub(crate) mod settings;
mod task;

use disvoice_protocol::{ErrorCode, PlaybackRequest};

pub(crate) use admin::{Switch, publish};
pub(crate) use allowed::stop_unallowed;
pub(crate) use handle::PlaybackHandle;
pub(crate) use launch::{Launch, LaunchError, launch, renamed};
pub(crate) use task::spawn;

use crate::net::Context;
use crate::net::dispatch::Caller;

/// Handles a request of protocol 14. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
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
        // Read and bounded, not served yet (T211, T220).
        PlaybackRequest::StartPlayback { .. } | PlaybackRequest::SearchPlayback { .. } => {
            Err(ErrorCode::InvalidState)
        }
    }
}
