//! Music and videos of the voice channels (F514 to F549): for now their
//! rights and their settings (F541, F542, F546), and the notes they leave in
//! the chat (F539, F540). The queues, the clock and the players are served
//! later.

mod admin;
pub(crate) mod notes;
pub(crate) mod settings;

use disvoice_protocol::{ErrorCode, PlaybackRequest};

pub(crate) use admin::{Switch, publish};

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
        PlaybackRequest::SetChannelPlayback { channel_id, policy } => {
            crate::layout::set_playback(context, caller, channel_id, policy).await
        }
        PlaybackRequest::SetPlaybackEnabled { state } => {
            admin::set_enabled(context, caller, state).await
        }
        PlaybackRequest::GetPlaybackStatus => admin::get_status(context, caller).await,
        // Read and bounded, not served yet (T209 to T222).
        PlaybackRequest::StartPlayback { .. }
        | PlaybackRequest::SearchPlayback { .. }
        | PlaybackRequest::ControlPlayback { .. }
        | PlaybackRequest::SetPlaybackVolume { .. }
        | PlaybackRequest::ClearPlaybackQueue { .. }
        | PlaybackRequest::StopPlayback { .. }
        | PlaybackRequest::WatchPlayback { .. }
        | PlaybackRequest::UnwatchPlayback { .. }
        | PlaybackRequest::ReportPlayback { .. }
        | PlaybackRequest::FetchPlayback { .. } => Err(ErrorCode::InvalidState),
    }
}
