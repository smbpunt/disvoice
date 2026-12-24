//! Announced screen shares (F118, F120, F124): pure logic, without network
//! or media. Who shares in which channel, who watches what, and the rules:
//! at most 3 shares per channel, only one per user, only one share
//! watched at a time, in their own voice channel.

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelId, ErrorCode, MAX_SHARES_PER_CHANNEL, ShareAudio, ShareInfo, ShareSource,
    ShareStopReason, UserId,
};

use crate::rights::Ownership;

/// Reason for the stop of a share requested by `stop_share`: by the
/// sharer, or by an admin (F124).
pub(crate) fn stop_reason(ownership: Ownership) -> ShareStopReason {
    match ownership {
        Ownership::Own => ShareStopReason::Stopped,
        Ownership::Others => ShareStopReason::StoppedByAdmin,
    }
}

/// Refused share or viewer request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ShareError {
    /// Already sharing.
    #[error("share already in progress")]
    AlreadySharing,
    /// The channel already carries the maximum of shares.
    #[error("too many shares in the channel")]
    LimitReached,
    /// The viewer is not in voice.
    #[error("not in voice")]
    OutsideVoice,
}

impl From<ShareError> for ErrorCode {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::AlreadySharing | ShareError::OutsideVoice => ErrorCode::InvalidState,
            ShareError::LimitReached => ErrorCode::ShareLimitReached,
        }
    }
}

/// Ongoing shares and viewers.
#[derive(Debug, Default)]
pub(crate) struct Shares {
    /// Shares, in the order of their announcement.
    active: Vec<ShareInfo>,
    /// Share watched by each viewer: viewer → sharer.
    watching: HashMap<UserId, UserId>,
}

impl Shares {
    /// Announces the share of `user` in `channel`, where they are in voice.
    pub(crate) fn start(
        &mut self,
        user: UserId,
        channel: ChannelId,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Result<ShareInfo, ShareError> {
        if self.of(user).is_some() {
            return Err(ShareError::AlreadySharing);
        }
        let in_channel = self.in_channel(channel).count();
        if in_channel >= MAX_SHARES_PER_CHANNEL {
            return Err(ShareError::LimitReached);
        }
        let share = ShareInfo {
            user_id: user,
            channel_id: channel,
            source,
            audio,
        };
        self.active.push(share);
        Ok(share)
    }

    /// Stops the share of `sharer`; its viewers watch
    /// nothing anymore. `None` if they were not sharing.
    pub(crate) fn stop(&mut self, sharer: UserId) -> Option<ShareInfo> {
        let index = self
            .active
            .iter()
            .position(|share| share.user_id == sharer)?;
        let share = self.active.remove(index);
        self.watching.retain(|_, watched| *watched != sharer);
        Some(share)
    }

    /// `spectator`, in voice in `seat`, watches the share of `sharer` in
    /// place of the one they were watching; nothing if this share is not in
    /// their channel (stopped in the meantime). Returns the sharer watched.
    pub(crate) fn watch(
        &mut self,
        spectator: UserId,
        seat: Option<ChannelId>,
        sharer: UserId,
    ) -> Result<Option<UserId>, ShareError> {
        let seat = seat.ok_or(ShareError::OutsideVoice)?;
        self.unwatch(spectator);
        if self.of(sharer).is_none_or(|share| share.channel_id != seat) {
            return Ok(None);
        }
        self.watching.insert(spectator, sharer);
        Ok(Some(sharer))
    }

    /// `spectator` watches nothing anymore.
    pub(crate) fn unwatch(&mut self, spectator: UserId) {
        self.watching.remove(&spectator);
    }

    /// `user` leaves voice: their share stops and they watch
    /// nothing anymore. Returns their stopped share, if they had one.
    pub(crate) fn left_voice(&mut self, user: UserId) -> Option<ShareInfo> {
        self.unwatch(user);
        self.stop(user)
    }

    /// Share of `sharer`.
    pub(crate) fn of(&self, sharer: UserId) -> Option<ShareInfo> {
        self.active
            .iter()
            .find(|share| share.user_id == sharer)
            .copied()
    }

    /// Share watched by `spectator`.
    #[cfg(test)]
    pub(crate) fn watched_by(&self, spectator: UserId) -> Option<UserId> {
        self.watching.get(&spectator).copied()
    }

    /// All ongoing shares, in the order of their announcement.
    pub(crate) fn all(&self) -> Vec<ShareInfo> {
        self.active.clone()
    }

    fn in_channel(&self, channel: ChannelId) -> impl Iterator<Item = &ShareInfo> {
        self.active
            .iter()
            .filter(move |share| share.channel_id == channel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    fn channel(id: u64) -> ChannelId {
        ChannelId::new(id).unwrap()
    }

    fn start(shares: &mut Shares, who: u64, room: u64) -> Result<ShareInfo, ShareError> {
        shares.start(
            user(who),
            channel(room),
            ShareSource::Screen,
            ShareAudio::Silent,
        )
    }

    /// F118: at most 3 shares per channel, only one per user.
    #[test]
    fn three_shares_per_channel_and_one_per_user() {
        let mut shares = Shares::default();
        for who in 1..=3 {
            assert!(start(&mut shares, who, 10).is_ok());
        }
        assert_eq!(start(&mut shares, 4, 10), Err(ShareError::LimitReached));
        assert_eq!(start(&mut shares, 1, 11), Err(ShareError::AlreadySharing));
        assert!(
            start(&mut shares, 4, 11).is_ok(),
            "other channel, other limit"
        );
        assert!(shares.stop(user(2)).is_some());
        assert!(start(&mut shares, 5, 10).is_ok(), "a place was freed");
        assert_eq!(
            ErrorCode::from(ShareError::LimitReached),
            ErrorCode::ShareLimitReached
        );
    }

    /// F120: one watches a single share, from their own channel; a share
    /// absent from it is not refused, and nothing is watched any more.
    #[test]
    fn spectators_watch_one_share_of_their_channel() {
        let mut shares = Shares::default();
        start(&mut shares, 1, 10).unwrap();
        start(&mut shares, 2, 10).unwrap();
        start(&mut shares, 3, 11).unwrap();
        let seat = Some(channel(10));
        assert_eq!(
            shares.watch(user(9), None, user(1)),
            Err(ShareError::OutsideVoice)
        );
        assert_eq!(
            ErrorCode::from(ShareError::OutsideVoice),
            ErrorCode::InvalidState
        );
        for absent in [user(7), user(3)] {
            assert_eq!(shares.watch(user(9), seat, user(1)), Ok(Some(user(1))));
            assert_eq!(shares.watch(user(9), seat, absent), Ok(None));
            assert_eq!(shares.watched_by(user(9)), None, "{absent:?}");
        }
        shares.watch(user(9), seat, user(1)).unwrap();
        shares.watch(user(9), seat, user(2)).unwrap();
        assert_eq!(shares.watched_by(user(9)), Some(user(2)), "switch");
        let refused = shares.watch(user(9), None, user(1));
        assert_eq!(refused, Err(ShareError::OutsideVoice));
        assert_eq!(shares.watched_by(user(9)), Some(user(2)), "unchanged");
        shares.unwatch(user(9));
        assert_eq!(shares.watched_by(user(9)), None);
    }

    /// F124: a stopped share has no more viewers; leaving voice
    /// stops their share and what they were watching.
    #[test]
    fn stops_release_spectators() {
        let mut shares = Shares::default();
        let share = start(&mut shares, 1, 10).unwrap();
        start(&mut shares, 2, 10).unwrap();
        let seat = Some(channel(10));
        shares.watch(user(2), seat, user(1)).unwrap();
        shares.watch(user(3), seat, user(1)).unwrap();
        shares.watch(user(1), seat, user(2)).unwrap();
        assert_eq!(shares.left_voice(user(1)), Some(share));
        assert_eq!(shares.watched_by(user(2)), None);
        assert_eq!(shares.watched_by(user(3)), None);
        assert_eq!(shares.left_voice(user(3)), None);
        assert_eq!(shares.stop(user(1)), None);
        assert_eq!(shares.all().len(), 1);
        assert_eq!(stop_reason(Ownership::Own), ShareStopReason::Stopped);
        assert_eq!(
            stop_reason(Ownership::Others),
            ShareStopReason::StoppedByAdmin
        );
    }
}
