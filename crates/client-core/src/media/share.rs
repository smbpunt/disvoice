//! State of an outgoing and of a watched share, pure logic: when to
//! encode, when to force a key frame, when to decode what arrives and
//! when to ask again for a key frame (F117, F120, F122). The encoding thread and
//! the `screen` session apply these decisions without making any others.

use std::time::{Duration, Instant};

use super::views::VideoId;
use disvoice_protocol::{
    MediaSession, RequestId, ServerMessage, SessionDescription, ShareAudio, ShareStopReason,
    UserId, VideoEvent, VideoKind, VideoLimits, WantedVersions,
};

/// Minimum interval between two key frame requests from a viewer: the
/// server does the same on its side (one every 500 ms per share).
const KEYFRAME_REQUEST_INTERVAL: Duration = Duration::from_millis(250);

/// Sound announced by `start_share` (F122): with sound only if its
/// capture started; otherwise the share goes out without sound, and everyone
/// sees it.
pub(crate) fn announced_audio(audio_started: bool) -> ShareAudio {
    if audio_started {
        ShareAudio::WithAudio
    } else {
        ShareAudio::Silent
    }
}

/// What is done with a captured image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FramePlan {
    /// Session not yet established (a write would be lost), or nobody
    /// receives this version (F468).
    Skip,
    /// To encode; `keyframe` forces a key frame.
    Encode { keyframe: bool },
}

/// Outgoing version of a share, as seen by its encoding thread.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OutgoingShare {
    open: bool,
    keyframe_wanted: bool,
    /// The viewers miss what the next images refer to: only a key frame may
    /// go out.
    broken: bool,
}

impl Default for OutgoingShare {
    fn default() -> Self {
        Self {
            open: false,
            keyframe_wanted: true,
            broken: true,
        }
    }
}

impl OutgoingShare {
    /// Session established and version received by someone: at each
    /// (re)opening, the stream starts again from a key frame.
    pub(crate) fn set_open(&mut self, open: bool) {
        if open && !self.open {
            self.restart();
        }
        self.open = open;
    }

    /// Another source or another session: the stream starts again from a key
    /// frame.
    pub(crate) fn restart(&mut self) {
        self.keyframe_wanted = true;
        self.broken = true;
    }

    /// The server asks for a key frame (PLI or FIR).
    pub(crate) fn keyframe_requested(&mut self) {
        self.keyframe_wanted = true;
    }

    /// What to do with the next captured image?
    pub(crate) fn plan(&self) -> FramePlan {
        if self.open {
            FramePlan::Encode {
                keyframe: self.keyframe_wanted,
            }
        } else {
            FramePlan::Skip
        }
    }

    /// Can this encoded image go out? An ordinary one waits for a key frame
    /// after a loss: it would show garbage. A late encoder still gives some.
    pub(crate) fn admits(&self, keyframe: bool) -> bool {
        keyframe || !self.broken
    }

    /// An image went out; a key frame satisfies the request.
    pub(crate) fn sent(&mut self, keyframe: bool) {
        if keyframe {
            self.keyframe_wanted = false;
            self.broken = false;
        }
    }

    /// An image did not go out (too big, queue full): what follows does not
    /// decode without a key frame.
    pub(crate) fn lost(&mut self) {
        self.restart();
    }
}

/// Fate of an image received by a viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameVerdict {
    /// To decode.
    Decode,
    /// Waiting for a key frame: ignored.
    Skip,
    /// Ignored, and a key frame is to be requested (PLI).
    SkipAndRequest,
}

/// Watched video, as seen by the `screen` session: we decode only from
/// a key frame, and any non-contiguous image (lost packets) makes us
/// wait and ask again for the next one. The sound is played only after the
/// first key frame, as the server relays it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WatchGate {
    awaiting_keyframe: bool,
    started: bool,
    last_request: Option<Instant>,
}

impl Default for WatchGate {
    /// We start watching: nothing is decoded before the first key frame.
    fn default() -> Self {
        Self {
            awaiting_keyframe: true,
            started: false,
            last_request: None,
        }
    }
}

impl WatchGate {
    /// Can the share sound be played?
    pub(crate) fn audio_allowed(&self) -> bool {
        self.started
    }

    /// Image received at `now`. Waiting for a key frame, the first image
    /// that is not one makes it be requested right away: the one the
    /// server requested by itself may have arrived before we started watching
    /// (switch), and it ignores a duplicate request (one every 500 ms
    /// per share).
    pub(crate) fn on_frame(
        &mut self,
        contiguous: bool,
        keyframe: bool,
        now: Instant,
    ) -> FrameVerdict {
        if keyframe {
            self.awaiting_keyframe = false;
            self.started = true;
            return FrameVerdict::Decode;
        }
        if !contiguous {
            self.awaiting_keyframe = true;
        }
        if !self.awaiting_keyframe {
            return FrameVerdict::Decode;
        }
        self.request(now)
    }

    /// An SDP answer has just been applied: `true` if a key frame must be requested
    /// now. The server relays on a new track
    /// as soon as its answer, and str0m discards what arrives on a track it does not
    /// know yet: the key frame requested by the server may have been lost
    /// there.
    pub(crate) fn answered(&mut self, now: Instant) -> bool {
        self.awaiting_keyframe && self.request(now) == FrameVerdict::SkipAndRequest
    }

    /// An image could not be decoded (error, decoder queue
    /// full): we wait for the next key frame; `true` if it must be
    /// requested now.
    pub(crate) fn lost(&mut self, now: Instant) -> bool {
        self.awaiting_keyframe = true;
        self.request(now) == FrameVerdict::SkipAndRequest
    }

    fn request(&mut self, now: Instant) -> FrameVerdict {
        let due = self
            .last_request
            .is_none_or(|last| now.saturating_duration_since(last) >= KEYFRAME_REQUEST_INTERVAL);
        if due {
            self.last_request = Some(now);
            FrameVerdict::SkipAndRequest
        } else {
            FrameVerdict::Skip
        }
    }
}

/// Server message that concerns a session's share chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScreenSignal {
    /// Answer to the `screen` session's offer.
    Answer(SessionDescription),
    /// The server refused the pending offer (error tied to its request).
    OfferRefused,
    /// New limits of the shares and the webcams (F125, F472, F473).
    Limits(VideoLimits),
    /// Versions of our own share or webcam that someone receives (F468).
    Wanted(VideoKind, WantedVersions),
    /// Our own share or webcam is stopped (by us, an admin, the channel's
    /// right or leaving voice, F124, F476).
    OwnEnded(VideoKind, ShareStopReason),
    /// A watched video is stopped.
    WatchedEnded(VideoId),
}

/// What the chain knows when a message arrives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SignalContext<'a> {
    /// User of the session.
    pub(crate) me: UserId,
    /// Watched videos.
    pub(crate) watched: &'a [VideoId],
    /// Request of the offer awaiting its answer, if the caller gave it.
    pub(crate) offer: Option<RequestId>,
}

impl SignalContext<'_> {
    fn stopped(&self, video: VideoId, reason: ShareStopReason) -> Option<ScreenSignal> {
        if video.user == self.me {
            Some(ScreenSignal::OwnEnded(video.kind, reason))
        } else {
            let watched = self.watched.contains(&video);
            watched.then_some(ScreenSignal::WatchedEnded(video))
        }
    }

    fn error(&self, request: Option<RequestId>) -> Option<ScreenSignal> {
        (request.is_some() && request == self.offer).then_some(ScreenSignal::OfferRefused)
    }
}

impl ScreenSignal {
    /// Extracts what concerns the share chain. The server never makes
    /// an offer in the `screen` session nor sends a candidate there
    /// (ICE-lite); voice has its own session.
    pub(crate) fn from_message(
        message: &ServerMessage,
        context: &SignalContext<'_>,
    ) -> Option<Self> {
        match message {
            ServerMessage::SdpAnswer { session, sdp } => match session {
                MediaSession::Screen => Some(Self::Answer(sdp.clone())),
                MediaSession::Voice => None,
            },
            ServerMessage::Video(event) => Self::from_video(event, context),
            ServerMessage::ShareStopped {
                user_id, reason, ..
            } => context.stopped(VideoId::share(*user_id), *reason),
            ServerMessage::Error { request_id, .. } => context.error(*request_id),
            ServerMessage::SdpOffer { .. }
            | ServerMessage::IceCandidate { .. }
            | ServerMessage::VoiceTrack { .. }
            | ServerMessage::Hello { .. }
            | ServerMessage::Welcome { .. }
            | ServerMessage::Ack { .. }
            | ServerMessage::Disconnected { .. }
            | ServerMessage::UserConnected { .. }
            | ServerMessage::UserDisconnected { .. }
            | ServerMessage::Roles(_)
            | ServerMessage::ServerRenamed { .. }
            | ServerMessage::ServerAccessChanged { .. }
            | ServerMessage::Settings(_)
            | ServerMessage::LayoutChanged { .. }
            | ServerMessage::ViewRefreshed { .. }
            | ServerMessage::VoiceJoined { .. }
            | ServerMessage::VoiceLeft { .. }
            | ServerMessage::SelfVoiceChanged { .. }
            | ServerMessage::SpeechRightChanged { .. }
            | ServerMessage::SpeakingChanged { .. }
            | ServerMessage::MessageCreated { .. }
            | ServerMessage::MessageEdited { .. }
            | ServerMessage::MessageDeleted { .. }
            | ServerMessage::History(_)
            | ServerMessage::ReactionChanged { .. }
            | ServerMessage::ReactionCleared { .. }
            | ServerMessage::Reactors { .. }
            | ServerMessage::MessagePinned { .. }
            | ServerMessage::MessageUnpinned { .. }
            | ServerMessage::Pins { .. }
            | ServerMessage::SearchResults { .. }
            | ServerMessage::Config(_)
            // Protocol 6 (files, GIFs, storage): not followed yet.
            | ServerMessage::UploadReady { .. }
            | ServerMessage::Gifs { .. }
            | ServerMessage::FileLimitsChanged { .. }
            | ServerMessage::GifLibraryChanged { .. }
            | ServerMessage::Storage { .. }
            | ServerMessage::CleanupPlan { .. }
            | ServerMessage::CleanupApplied { .. }
            | ServerMessage::HistoryReset { .. }
            | ServerMessage::StorageAlert { .. }
            // Protocol 8 (profile): not followed yet (T103 to T114).
            | ServerMessage::Profile(_)
            // Protocol 9 (direct messages): not followed yet.
            | ServerMessage::Direct(_)
            // Protocol 10 (link previews): nothing to do with sharing.
            | ServerMessage::LinkPreview(_)
            // Protocol 11 (priority speaker): followed by the server state.
            | ServerMessage::Priority(_)
            // Protocol 14 (music and videos): nothing to do with sharing.
            | ServerMessage::Playback(_)
            | ServerMessage::Members(_)
            // Protocol 13 (theme of the server): nothing to do with sharing.
            | ServerMessage::Theme(_)
            | ServerMessage::ServerMuteChanged { .. }
            | ServerMessage::VoiceMoved { .. }
            | ServerMessage::ShareStarted { .. } => None,
        }
    }

    /// Among the messages of protocol 12: the limits, the versions to send, and
    /// the end of a webcam.
    fn from_video(event: &VideoEvent, context: &SignalContext<'_>) -> Option<Self> {
        match event {
            VideoEvent::VideoLimitsChanged { limits } => Some(Self::Limits(*limits)),
            VideoEvent::VideoVersionsWanted { kind, versions } => {
                Some(Self::Wanted(*kind, versions.clone()))
            }
            VideoEvent::WebcamStopped {
                user_id, reason, ..
            } => {
                let video = VideoId {
                    user: *user_id,
                    kind: VideoKind::Webcam,
                };
                context.stopped(video, *reason)
            }
            VideoEvent::ShareUpdated { .. }
            | VideoEvent::WebcamStarted { .. }
            | VideoEvent::VideoViewsServed { .. }
            | VideoEvent::ShareWatchers { .. } => None,
        }
    }
}

#[cfg(test)]
mod tests;
