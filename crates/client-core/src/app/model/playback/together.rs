//! "Watch together" on the preview of a video (F518): launches it in my voice
//! channel, its note going to the channel of the link. The server reads the
//! video in the message itself.

use disvoice_protocol::{
    ClientMessage, FeatureState, LinkPreview, MessageId, PlaybackMedia, PlaybackRequest,
    PlaybackTarget, YoutubeLink,
};

use super::super::super::command::{Asked, Command};
use super::super::super::composer::command::CommandWord;
use super::super::super::playback::{ChannelFacts, PlaybackRefusal};
use super::super::super::states::ServerStates;
use super::super::{AppModel, Slot};
use super::Place;
use super::commands::channel_of;
use super::orders::Pressed;
use crate::state::ServerState;

/// "Watch together" in a chat, for the previews that show a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Together {
    /// Not drawn: a conversation, or the function is off (F542).
    Absent,
    /// Greyed, for this reason.
    Refused(PlaybackRefusal),
    /// It launches.
    Possible,
}

impl Together {
    /// In the chat `place`, `voice` being the active voice all servers
    /// combined, `online` the connection to its server.
    pub(crate) fn of(
        place: Place,
        state: &ServerState,
        voice: Option<Place>,
        online: bool,
    ) -> Self {
        match state.features().playback {
            FeatureState::Disabled => return Self::Absent,
            FeatureState::Enabled => {}
        }
        let channel = channel_of(place, state, voice);
        let allowed =
            channel.and_then(|channel| ChannelFacts::of(state, channel).check(CommandWord::Watch));
        match allowed {
            Err(PlaybackRefusal::InConversation) => Self::Absent,
            Ok(()) | Err(_) if !online => Self::Refused(PlaybackRefusal::Offline),
            Ok(()) => Self::Possible,
            Err(refusal) => Self::Refused(refusal),
        }
    }
}

/// Does this preview show one video: neither a playlist, nor a channel, nor
/// another site?
pub(crate) fn shows_a_video(preview: &LinkPreview) -> bool {
    match YoutubeLink::parse(preview.address().as_str()) {
        Ok(YoutubeLink::Video(_)) => true,
        Ok(YoutubeLink::Playlist(_)) | Err(_) => false,
    }
}

impl AppModel {
    /// Click on "Watch together" under this message of the displayed chat;
    /// nothing if it is gone, no longer shows a video, or launches nothing.
    pub(in super::super) fn watch_together(
        &mut self,
        message: MessageId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some((server, preview, _)) = self.clicked_preview(message, states) else {
            return Vec::new();
        };
        let place = self.chat_shown(states).filter(|(at, _)| *at == server);
        let Some((place, state)) = place.zip(states.state(server)) else {
            return Vec::new();
        };
        let online = self.slot(server).is_some_and(Slot::is_online);
        let together = Together::of(place, state, states.active_voice(), online);
        if !shows_a_video(&preview)
            || together != Together::Possible
            || !self.first_press(Pressed::Together(place, message))
        {
            return Vec::new();
        }
        let start = PlaybackRequest::StartPlayback {
            text_channel_id: place.1,
            media: PlaybackMedia::Video,
            target: PlaybackTarget::Message {
                message_id: message,
            },
        };
        vec![Command::Ask {
            server,
            message: ClientMessage::Playback(start),
            asked: Asked::Launch(self.next_ticket()),
        }]
    }
}
