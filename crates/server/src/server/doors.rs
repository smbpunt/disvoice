//! Doors of the integration tests into a real server, as long as nothing can be
//! launched by a request: T211 removes them.

use disvoice_protocol::{
    ChannelId, ErrorCode, PlaybackMedia, PlaybackNote, PreviewTitle, QueuePlace, UserId, VideoId,
};

use super::RunningServer;
use crate::net::internal;
use crate::playback::notes::{self, NoteOrigin};
use crate::playback::{Launch, LaunchError, launch};

impl RunningServer {
    /// Leaves the note of a playback in the chat, as an entry of `requester`
    /// launched from `text_channel` does (F539). For the integration tests.
    #[doc(hidden)]
    pub async fn leave_playback_note(
        &self,
        requester: UserId,
        text_channel: ChannelId,
        note: PlaybackNote,
    ) {
        if let Some(context) = self.context.upgrade() {
            notes::leave(&context, NoteOrigin::new(requester, text_channel), note).await;
        }
    }

    /// Launches a video as `requester`, from their voice channel, as a link
    /// written in `text_channel` will do; its place in the queue.
    #[doc(hidden)]
    pub async fn launch_playback(
        &self,
        requester: UserId,
        text_channel: ChannelId,
        (video_id, title): (VideoId, PreviewTitle),
    ) -> Result<QueuePlace, ErrorCode> {
        let context = self.context.upgrade().ok_or(ErrorCode::Internal)?;
        let seats = context.voice.states().await.map_err(internal)?;
        let seat = seats.iter().find(|seat| seat.user_id == requester);
        let entry = Launch {
            requester,
            voice_channel: seat.ok_or(ErrorCode::InvalidState)?.channel_id,
            text_channel,
            media: PlaybackMedia::Video,
            video_id,
            title,
            duration: None,
        };
        let launched = launch(&context, entry).await;
        launched.map_err(|error| match error {
            LaunchError::Refused(refusal) => refusal.into(),
            LaunchError::NotInChannel | LaunchError::QueueFull => ErrorCode::InvalidState,
            LaunchError::Internal => ErrorCode::Internal,
        })
    }
}
