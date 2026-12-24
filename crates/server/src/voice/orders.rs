//! Voice moderation, share and priority orders passed to the voice task,
//! and their execution by the relay.

use disvoice_protocol::{
    ChannelId, ErrorCode, PriorityState, SelfVoice, ServerMute, ShareAudio, ShareInfo, ShareSource,
    ShareStopReason, UserId, VideoViews, VoiceLeaveReason, VoiceState,
};

use super::mutes::MuteRevision;
use super::presence::Participant;
use super::relay::Relay;

/// Gesture of an admin on the voice of a user, already authorized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moderation {
    /// Mutes or unmutes their mic (F108).
    Mute(UserId, ServerMute, MuteRevision),
    /// Moves them to this channel, as a guest or not (F110).
    Move {
        /// User moved.
        user: UserId,
        /// Destination voice channel.
        channel: ChannelId,
        /// Guest of a reserved channel.
        guest: bool,
    },
    /// Removes them from voice (F111).
    Remove(UserId),
}

/// Change of place of a session in voice, rights already verified.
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
    /// Frees these seats (F74, F110).
    Evict(Vec<Eviction>),
}

/// Voice seat to free: its channel disappeared or is no longer visible
/// to its occupant (F74, F110).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Eviction {
    /// Occupant.
    pub(crate) user: UserId,
    /// Channel they leave; a seat already changed is not freed.
    pub(crate) channel: ChannelId,
    /// `deleted` or `restricted` (F136).
    pub(crate) reason: VoiceLeaveReason,
}

/// Request on announced shares, rights already verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareOrder {
    /// Announces a share in this channel.
    Start {
        /// Sharer.
        who: Participant,
        /// Its voice channel, where the right was verified.
        channel: ChannelId,
        /// Screen or window.
        source: ShareSource,
        /// With or without sound.
        audio: ShareAudio,
    },
    /// The share of this session changes source or sound (F456).
    Update {
        /// Sharer.
        who: Participant,
        /// Screen or window.
        source: ShareSource,
        /// With or without sound.
        audio: ShareAudio,
    },
    /// Stops these shares, for this reason.
    Stop(Vec<UserId>, ShareStopReason),
    /// Stops one specific share; `not_found` if it does not exist.
    StopOne(UserId, ShareStopReason),
    /// Watches this list of videos, already checked, in place of the
    /// previous one (F461).
    SetViews(Participant, VideoViews),
}

/// Order on a priority (F429, F441), right already verified.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PriorityOrder {
    /// This session takes or gives back the priority.
    Set(Participant, PriorityState),
    /// This user no longer has the right to it.
    Revoke(UserId),
}

/// What voice shows at once: presences and ongoing shares.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoiceSnapshot {
    /// Presences, by increasing user.
    pub(crate) states: Vec<VoiceState>,
    /// Shares, in the order of their announcement.
    pub(crate) shares: Vec<ShareInfo>,
}

pub(super) fn seat(relay: &mut Relay, change: SeatChange) -> Result<(), ErrorCode> {
    match change {
        SeatChange::Join(who, channel, self_voice) => relay.join(who, channel, self_voice),
        SeatChange::Leave(user, reason) => relay.leave(user, reason),
        SeatChange::Disconnect(who, reason) => relay.disconnect(who, reason),
        SeatChange::SetSelfVoice(who, state) => return relay.set_self_voice(who, state),
        SeatChange::Evict(evictions) => relay.evict(&evictions),
    };
    Ok(())
}

pub(super) fn moderate(relay: &mut Relay, order: Moderation) -> Result<(), ErrorCode> {
    match order {
        Moderation::Mute(user, state, revision) => {
            relay.set_mute(user, state, revision);
            Ok(())
        }
        Moderation::Move {
            user,
            channel,
            guest,
        } => relay.move_voice(user, channel, guest),
        Moderation::Remove(user) => relay.remove(user),
    }
}

pub(super) fn share(relay: &mut Relay, order: ShareOrder) -> Result<(), ErrorCode> {
    match order {
        ShareOrder::Start {
            who,
            channel,
            source,
            audio,
        } => relay.start_share(who, channel, source, audio),
        ShareOrder::Update { who, source, audio } => relay.update_share(who, source, audio),
        ShareOrder::Stop(sharers, reason) => {
            relay.stop_shares(&sharers, reason);
            Ok(())
        }
        ShareOrder::StopOne(sharer, reason) => relay.stop_share(sharer, reason),
        ShareOrder::SetViews(who, views) => relay.set_views(who, &views),
    }
}

pub(super) fn priority(relay: &mut Relay, order: PriorityOrder) -> Result<(), ErrorCode> {
    match order {
        PriorityOrder::Set(who, state) => relay.set_priority(who, state),
        PriorityOrder::Revoke(user) => {
            relay.end_priority(user);
            Ok(())
        }
    }
}
