//! Access to the voice task (and, for the `screen` session, to that of
//! the screen) from the WebSocket sessions: one command per request.

use std::net::IpAddr;

use disvoice_protocol::{
    ChannelId, ErrorCode, IceCandidateLine, MediaId, OfferedTracks, SelfVoice, SessionDescription,
    SpeakingState, UserId, VideoLimits, VoiceLeaveReason, VoiceState,
};
use tokio::sync::{mpsc, oneshot};

use super::orders::{Eviction, Moderation, PriorityOrder, SeatChange, VideoOrder, VoiceSnapshot};
use super::presence::Participant;
use super::screen::ScreenHandle;

/// Response to a voice request.
pub(super) type Reply = oneshot::Sender<Result<(), ErrorCode>>;

/// Command passed to the voice task.
pub(super) enum Command {
    Seat {
        change: SeatChange,
        reply: Reply,
    },
    Offer {
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        reply: Reply,
    },
    Answer {
        who: Participant,
        sdp: SessionDescription,
        reply: Reply,
    },
    Candidate {
        who: Participant,
        candidate: IceCandidateLine,
        reply: Reply,
    },
    TracksRead {
        who: Participant,
        mids: Vec<MediaId>,
    },
    Speaking {
        who: Participant,
        state: SpeakingState,
        reply: Reply,
    },
    Snapshot {
        reply: oneshot::Sender<VoiceSnapshot>,
    },
    Moderate {
        order: Moderation,
        reply: Reply,
    },
    Video {
        order: VideoOrder,
        reply: Reply,
    },
    VideoLimits {
        limits: VideoLimits,
        reply: Reply,
    },
    TellWatchers {
        reader: UserId,
    },
    Priority {
        order: PriorityOrder,
        reply: Reply,
    },
    SeatOf {
        who: Participant,
        reply: oneshot::Sender<Option<ChannelId>>,
    },
}

/// The voice task stopped.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("voice task stopped")]
pub(crate) struct VoiceClosed;

/// Access to the voice task, cloneable between sessions.
#[derive(Clone)]
pub(crate) struct VoiceHandle {
    pub(super) commands: mpsc::Sender<Command>,
    pub(super) screen: ScreenHandle,
}

impl VoiceHandle {
    /// `who` joins the voice channel `channel` (already verified) with their
    /// mic/headset state; they leave the previous one. `voice_joined` (and
    /// `voice_left`) broadcast.
    pub(crate) async fn join(
        &self,
        who: Participant,
        channel: ChannelId,
        self_voice: SelfVoice,
    ) -> Result<(), ErrorCode> {
        self.seat(SeatChange::Join(who, channel, self_voice)).await
    }

    /// `user` leaves voice for this reason, whatever their
    /// session: `leave_voice` request, `join_voice` to a channel deleted
    /// or reserved in the meantime, kick or ban. The response arrives
    /// once `voice_left` is handed to the registry: the caller can then
    /// announce the disconnection (`user_disconnected`).
    pub(crate) async fn leave(
        &self,
        user: UserId,
        reason: VoiceLeaveReason,
    ) -> Result<(), ErrorCode> {
        self.seat(SeatChange::Leave(user, reason)).await
    }

    /// End of a session: the user leaves voice if their seat
    /// belongs to this session. The response arrives once `voice_left` is
    /// handed to the registry, before the session leaves it.
    pub(crate) async fn disconnect(
        &self,
        who: Participant,
        reason: VoiceLeaveReason,
    ) -> Result<(), VoiceClosed> {
        // No error logged: at server shutdown, the voice task
        // may stop before the sessions.
        let (reply, response) = oneshot::channel();
        let change = SeatChange::Disconnect(who, reason);
        let command = Command::Seat { change, reply };
        self.commands.send(command).await.map_err(|_| VoiceClosed)?;
        // A session end is always accepted by the relay.
        let _accepted = response.await.map_err(|_| VoiceClosed)?;
        Ok(())
    }

    /// `set_self_voice` (F140); outside voice, `invalid_state`.
    pub(crate) async fn set_self_voice(
        &self,
        who: Participant,
        state: SelfVoice,
    ) -> Result<(), ErrorCode> {
        self.seat(SeatChange::SetSelfVoice(who, state)).await
    }

    /// Frees these seats (channel deleted, became reserved, role lost):
    /// their occupants leave the channel (`voice_left`, with the reason of
    /// each). The response arrives once the departures are handed to the registry,
    /// before any later broadcast of the caller.
    pub(crate) async fn evict(&self, evictions: Vec<Eviction>) -> Result<(), ErrorCode> {
        self.seat(SeatChange::Evict(evictions)).await
    }

    /// SDP offer of the client for their `screen` session (F117, F120), with
    /// the role of its lines; returns the SDP answer.
    pub(crate) async fn screen_offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
        tracks: OfferedTracks,
    ) -> Result<SessionDescription, ErrorCode> {
        self.screen.offer(who, local_ip, sdp, tracks).await
    }

    /// ICE candidate of the client for their `screen` session.
    pub(crate) async fn screen_candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.screen.candidate(who, candidate).await
    }

    /// New limits of the videos (F125, F470, F472 to F474), applied live by
    /// the relay. The settings of an admin all go through here.
    pub(crate) async fn set_video_limits(&self, limits: VideoLimits) -> Result<(), ErrorCode> {
        self.request(|reply| Command::VideoLimits { limits, reply })
            .await
    }

    /// Tells `reader`, whose session was just handed its whole state, who
    /// watches the shares (F460), if they are among those who may know.
    pub(crate) async fn tell_watchers(&self, reader: UserId) -> Result<(), VoiceClosed> {
        let command = Command::TellWatchers { reader };
        self.commands.send(command).await.map_err(|_| VoiceClosed)
    }

    /// SDP offer of the client; `local_ip` is the server address as seen by them.
    pub(crate) async fn offer(
        &self,
        who: Participant,
        local_ip: IpAddr,
        sdp: SessionDescription,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Offer {
            who,
            local_ip,
            sdp,
            reply,
        })
        .await
    }

    /// SDP answer of the client to a renegotiation.
    pub(crate) async fn answer(
        &self,
        who: Participant,
        sdp: SessionDescription,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Answer { who, sdp, reply })
            .await
    }

    /// ICE candidate of the client.
    pub(crate) async fn candidate(
        &self,
        who: Participant,
        candidate: IceCandidateLine,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Candidate {
            who,
            candidate,
            reply,
        })
        .await
    }

    /// The client read the `voice_track` of these tracks: their voices can go
    /// out.
    pub(crate) async fn tracks_read(
        &self,
        who: Participant,
        mids: Vec<MediaId>,
    ) -> Result<(), VoiceClosed> {
        let command = Command::TracksRead { who, mids };
        self.commands.send(command).await.map_err(|_| VoiceClosed)
    }

    /// Start or end of speech (F25).
    pub(crate) async fn speaking(
        &self,
        who: Participant,
        state: SpeakingState,
    ) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Speaking { who, state, reply })
            .await
    }

    /// Current presences and videos, for `welcome`.
    pub(crate) async fn snapshot(&self) -> Result<VoiceSnapshot, VoiceClosed> {
        let (reply, response) = oneshot::channel();
        let command = Command::Snapshot { reply };
        self.commands.send(command).await.map_err(|_| VoiceClosed)?;
        response.await.map_err(|_| VoiceClosed)
    }

    /// Current presences.
    pub(crate) async fn states(&self) -> Result<Vec<VoiceState>, VoiceClosed> {
        Ok(self.snapshot().await?.states)
    }

    /// Voice channel of the session of `who`, if they are in one.
    pub(crate) async fn seat_of(&self, who: Participant) -> Result<Option<ChannelId>, ErrorCode> {
        let (reply, response) = oneshot::channel();
        let command = Command::SeatOf { who, reply };
        self.commands
            .send(command)
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?;
        response
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))
    }

    /// Gesture of an admin, already authorized (F108, F110, F111).
    pub(crate) async fn moderate(&self, order: Moderation) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Moderate { order, reply })
            .await
    }

    /// Request on the videos, rights already verified (F118, F120, F124, F470,
    /// F477).
    pub(crate) async fn video(&self, order: VideoOrder) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Video { order, reply }).await
    }

    /// Start or end of a priority, right already verified (F429, F441).
    pub(crate) async fn priority(&self, order: PriorityOrder) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Priority { order, reply })
            .await
    }

    async fn seat(&self, change: SeatChange) -> Result<(), ErrorCode> {
        self.request(|reply| Command::Seat { change, reply }).await
    }

    async fn request(&self, command: impl FnOnce(Reply) -> Command) -> Result<(), ErrorCode> {
        let (reply, response) = oneshot::channel();
        self.commands
            .send(command(reply))
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?;
        response
            .await
            .map_err(|_| crate::net::internal(VoiceClosed))?
    }
}
