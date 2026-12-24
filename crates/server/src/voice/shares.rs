//! Announced screen shares (F118, F124, F456): pure logic, without network
//! or media. Who shares in which channel, and the rules: at most 3 shares per
//! channel, only one per user. Who watches them: `views`.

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

/// Refused share.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ShareError {
    /// Already sharing.
    #[error("share already in progress")]
    AlreadySharing,
    /// The channel already carries the maximum of shares.
    #[error("too many shares in the channel")]
    LimitReached,
}

impl From<ShareError> for ErrorCode {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::AlreadySharing => ErrorCode::InvalidState,
            ShareError::LimitReached => ErrorCode::ShareLimitReached,
        }
    }
}

/// Ongoing shares.
#[derive(Debug, Default)]
pub(crate) struct Shares {
    /// Shares, in the order of their announcement.
    active: Vec<ShareInfo>,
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

    /// The share of `user` changes source or sound (F456), in its place.
    /// `None` if they were not sharing.
    pub(crate) fn update(
        &mut self,
        user: UserId,
        source: ShareSource,
        audio: ShareAudio,
    ) -> Option<ShareInfo> {
        let share = self.active.iter_mut().find(|share| share.user_id == user)?;
        *share = ShareInfo {
            source,
            audio,
            ..*share
        };
        Some(*share)
    }

    /// Stops the share of `sharer`. `None` if they were not sharing.
    pub(crate) fn stop(&mut self, sharer: UserId) -> Option<ShareInfo> {
        let index = self
            .active
            .iter()
            .position(|share| share.user_id == sharer)?;
        Some(self.active.remove(index))
    }

    /// Share of `sharer`.
    pub(crate) fn of(&self, sharer: UserId) -> Option<ShareInfo> {
        self.active
            .iter()
            .find(|share| share.user_id == sharer)
            .copied()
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

    /// F456: a share changes source and sound without losing its place among
    /// those of its channel.
    #[test]
    fn a_share_changes_source_in_its_place() {
        let mut shares = Shares::default();
        for who in 1..=3 {
            start(&mut shares, who, 10).unwrap();
        }
        let (source, audio) = (ShareSource::Window, ShareAudio::WithAudio);
        let updated = shares.update(user(2), source, audio).unwrap();
        let expected = ShareInfo {
            user_id: user(2),
            channel_id: channel(10),
            source,
            audio,
        };
        assert_eq!(updated, expected);
        assert_eq!(shares.all()[1], expected);
        assert_eq!(shares.all().len(), 3);
        assert_eq!(shares.update(user(4), source, audio), None);
    }

    /// F124: a share stops once, for a reason that says who stopped it.
    #[test]
    fn a_share_stops_once() {
        let mut shares = Shares::default();
        let share = start(&mut shares, 1, 10).unwrap();
        start(&mut shares, 2, 10).unwrap();
        assert_eq!(shares.stop(user(1)), Some(share));
        assert_eq!(shares.stop(user(1)), None);
        assert_eq!(shares.all().len(), 1);
        assert_eq!(stop_reason(Ownership::Own), ShareStopReason::Stopped);
        assert_eq!(
            stop_reason(Ownership::Others),
            ShareStopReason::StoppedByAdmin
        );
    }
}
