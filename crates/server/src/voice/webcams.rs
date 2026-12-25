//! Webcams on (F470, F476): pure logic, without network or media. Whose, in
//! which channel, and the rules: one per user, and a maximum per channel that
//! an admin sets.

use disvoice_protocol::{ChannelId, ErrorCode, UserId, WebcamInfo, WebcamsPerChannel};

/// Refused webcam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum WebcamError {
    /// Theirs is already on.
    #[error("webcam already on")]
    AlreadyOn,
    /// The channel already carries the maximum of webcams.
    #[error("too many webcams in the channel")]
    LimitReached,
}

impl From<WebcamError> for ErrorCode {
    fn from(error: WebcamError) -> Self {
        match error {
            WebcamError::AlreadyOn => ErrorCode::InvalidState,
            WebcamError::LimitReached => ErrorCode::WebcamLimitReached,
        }
    }
}

/// Webcams on, and how many a channel can carry.
#[derive(Debug)]
pub(crate) struct Webcams {
    limit: WebcamsPerChannel,
    /// In the order in which they were turned on.
    active: Vec<WebcamInfo>,
}

impl Webcams {
    /// None on, at most `limit` per channel.
    pub(crate) fn new(limit: WebcamsPerChannel) -> Self {
        Self {
            limit,
            active: Vec::new(),
        }
    }

    /// New maximum per channel: those already on stay on, even beyond it.
    pub(crate) fn set_limit(&mut self, limit: WebcamsPerChannel) {
        self.limit = limit;
    }

    /// Turns on the webcam of `user` in `channel`, where they are in voice.
    pub(crate) fn start(&mut self, user: UserId, channel: ChannelId) -> Result<(), WebcamError> {
        if self.of(user).is_some() {
            return Err(WebcamError::AlreadyOn);
        }
        let others = self
            .active
            .iter()
            .filter(|webcam| webcam.channel_id == channel);
        if others.count() as u64 >= self.limit.get() {
            return Err(WebcamError::LimitReached);
        }
        self.active.push(WebcamInfo {
            user_id: user,
            channel_id: channel,
        });
        Ok(())
    }

    /// Turns off the webcam of `user`. `None` if it was not on.
    pub(crate) fn stop(&mut self, user: UserId) -> Option<WebcamInfo> {
        let index = self
            .active
            .iter()
            .position(|webcam| webcam.user_id == user)?;
        Some(self.active.remove(index))
    }

    /// Webcam of `user`.
    pub(crate) fn of(&self, user: UserId) -> Option<WebcamInfo> {
        self.active
            .iter()
            .find(|webcam| webcam.user_id == user)
            .copied()
    }

    /// All the webcams on, in the order in which they were turned on.
    pub(crate) fn all(&self) -> &[WebcamInfo] {
        &self.active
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

    fn webcams(limit: u64) -> Webcams {
        Webcams::new(WebcamsPerChannel::new(limit).unwrap())
    }

    /// F470: a maximum per channel, one webcam per user.
    #[test]
    fn a_channel_carries_its_maximum_of_webcams() {
        let mut webcams = webcams(8);
        for who in 1..=8 {
            assert_eq!(webcams.start(user(who), channel(10)), Ok(()));
        }
        let ninth = webcams.start(user(9), channel(10));
        assert_eq!(ninth, Err(WebcamError::LimitReached));
        assert_eq!(webcams.start(user(9), channel(11)), Ok(()));
        let twice = webcams.start(user(1), channel(11));
        assert_eq!(twice, Err(WebcamError::AlreadyOn));
        assert!(webcams.stop(user(3)).is_some());
        assert_eq!(webcams.start(user(3), channel(10)), Ok(()));
        let codes = [WebcamError::AlreadyOn, WebcamError::LimitReached].map(ErrorCode::from);
        let expected = [ErrorCode::InvalidState, ErrorCode::WebcamLimitReached];
        assert_eq!(codes, expected);
    }

    /// F470: a lower maximum turns off no webcam, it refuses the next ones.
    #[test]
    fn a_lower_maximum_only_refuses_the_next_ones() {
        let mut webcams = webcams(3);
        for who in 1..=3 {
            webcams.start(user(who), channel(10)).unwrap();
        }
        webcams.set_limit(WebcamsPerChannel::new(2).unwrap());
        assert_eq!(webcams.all().len(), 3);
        for who in 1..=2 {
            let refused = webcams.start(user(4), channel(10));
            assert_eq!(refused, Err(WebcamError::LimitReached));
            webcams.stop(user(who)).unwrap();
        }
        assert_eq!(webcams.start(user(4), channel(10)), Ok(()));
    }

    #[test]
    fn a_webcam_stops_once_and_the_order_is_kept() {
        let mut webcams = webcams(8);
        for who in [3, 1, 2] {
            webcams.start(user(who), channel(10)).unwrap();
        }
        let stopped = WebcamInfo {
            user_id: user(1),
            channel_id: channel(10),
        };
        assert_eq!(webcams.of(user(1)), Some(stopped));
        assert_eq!(webcams.stop(user(1)), Some(stopped));
        assert_eq!(webcams.stop(user(1)), None);
        assert_eq!(webcams.of(user(1)), None);
        let order: Vec<UserId> = webcams.all().iter().map(|webcam| webcam.user_id).collect();
        assert_eq!(order, [user(3), user(2)]);
    }
}
