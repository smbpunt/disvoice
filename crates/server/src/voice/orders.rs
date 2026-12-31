//! Voice moderation, seat and video orders passed to the voice task, and
//! their execution by the relay, which judges the rights when it acts.

use std::time::Instant;

use disvoice_protocol::{
    ChannelId, ErrorCode, SelfVoice, ServerMute, ShareAudio, ShareEnd, ShareInfo, ShareSource,
    UserId, VideoViews, VoiceLeaveReason, VoiceState, WebcamInfo,
};

use super::mutes::MuteRevision;
use super::presence::Participant;
use super::relay::Relay;
use super::views::VideoId;

/// Gesture of a moderator on the voice of a user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moderation {
    /// Asks whether `by` may mute them, before the write: nobody but the relay
    /// knows who is in voice, and where (F600).
    CanMute {
        /// Who asks for it.
        by: UserId,
        /// User to mute, or to give their microphone back.
        user: UserId,
    },
    /// Mutes or unmutes their mic (F108): already written, and judged with
    /// the write.
    Mute(UserId, ServerMute, MuteRevision),
    /// Moves them to this channel, as a guest where they do not see it
    /// (F110).
    Move {
        /// Who asks for it.
        by: UserId,
        /// User moved.
        user: UserId,
        /// Destination voice channel.
        channel: ChannelId,
    },
    /// Makes them leave voice before the server disconnects them (F40, F136);
    /// outside voice, nothing to do.
    Kick {
        /// Who asks for it.
        by: UserId,
        /// User disconnected.
        user: UserId,
    },
    /// Removes them from voice (F111).
    Remove {
        /// Who asks for it.
        by: UserId,
        /// User removed.
        user: UserId,
    },
}

/// Change of place of a session in voice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SeatChange {
    /// Joins this channel with this mic/headset state (F140).
    Join(Participant, ChannelId, SelfVoice),
    /// Leaves voice, whatever their session, for this reason.
    Leave(UserId, VoiceLeaveReason),
    /// End of this session, for this reason.
    Disconnect(Participant, VoiceLeaveReason),
    /// Changes their mic/headset state (F140); outside voice, refused.
    SetSelfVoice(Participant, SelfVoice),
}

/// Request on the videos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VideoOrder {
    /// Announces a share in the channel where they are.
    StartShare {
        /// Sharer.
        who: Participant,
        /// Screen or window.
        source: ShareSource,
        /// With or without sound.
        audio: ShareAudio,
    },
    /// Announces their webcam in the channel where they are (F470).
    StartWebcam(Participant),
    /// The share of this session changes source or sound (F456).
    UpdateShare {
        /// Sharer.
        who: Participant,
        /// Screen or window.
        source: ShareSource,
        /// With or without sound.
        audio: ShareAudio,
    },
    /// Stops a video; `not_found` if it is not on.
    Stop {
        /// Who asks for it: its sender, or an admin.
        by: UserId,
        /// Which one.
        video: VideoId,
        /// Why, according to them.
        claimed: ShareEnd,
    },
    /// Watches this list of videos, already checked, in place of the
    /// previous one (F461).
    SetViews(Participant, VideoViews),
}

/// What voice shows at once: presences and videos.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoiceSnapshot {
    /// Presences, by increasing user.
    pub(crate) states: Vec<VoiceState>,
    /// Shares, in the order of their announcement.
    pub(crate) shares: Vec<ShareInfo>,
    /// Webcams, in the order in which they were turned on.
    pub(crate) webcams: Vec<WebcamInfo>,
}

impl VoiceSnapshot {
    /// Every video on, and its channel.
    pub(crate) fn videos(&self) -> impl Iterator<Item = (VideoId, ChannelId)> + '_ {
        let shares = self
            .shares
            .iter()
            .map(|share| (VideoId::share(share.user_id), share.channel_id));
        let webcams = self
            .webcams
            .iter()
            .map(|webcam| (VideoId::webcam(webcam.user_id), webcam.channel_id));
        shares.chain(webcams)
    }
}

pub(super) fn seat(relay: &mut Relay, change: SeatChange, now: Instant) -> Result<(), ErrorCode> {
    match change {
        SeatChange::Join(who, channel, self_voice) => {
            return relay.join(who, channel, self_voice, now);
        }
        SeatChange::Leave(user, reason) => relay.leave(user, reason, now),
        SeatChange::Disconnect(who, reason) => relay.disconnect(who, reason, now),
        SeatChange::SetSelfVoice(who, state) => return relay.set_self_voice(who, state),
    };
    Ok(())
}

pub(super) fn moderate(
    relay: &mut Relay,
    order: Moderation,
    now: Instant,
) -> Result<(), ErrorCode> {
    match order {
        Moderation::CanMute { by, user } => relay.can_mute((by, user)),
        Moderation::Mute(user, state, revision) => {
            relay.set_mute(user, state, revision);
            Ok(())
        }
        Moderation::Move { by, user, channel } => relay.move_voice((by, user), channel, now),
        Moderation::Kick { by, user } => relay.kick((by, user), now),
        Moderation::Remove { by, user } => relay.remove((by, user), now),
    }
}

pub(super) fn video(relay: &mut Relay, order: VideoOrder) -> Result<(), ErrorCode> {
    match order {
        VideoOrder::StartShare { who, source, audio } => relay.start_share(who, source, audio),
        VideoOrder::StartWebcam(who) => relay.start_webcam(who),
        VideoOrder::UpdateShare { who, source, audio } => relay.update_share(who, source, audio),
        VideoOrder::Stop { by, video, claimed } => relay.stop_video_by(by, video, claimed),
        VideoOrder::SetViews(who, views) => relay.set_views(who, &views),
    }
}
