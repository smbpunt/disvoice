//! Partages d'écran annoncés (F118, F120, F124) : logique pure, sans réseau
//! ni média. Qui partage dans quel canal, qui regarde quoi, et les règles :
//! 3 partages au plus par canal, un seul par utilisateur, un seul partage
//! regardé à la fois, dans son propre canal vocal.

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelId, ErrorCode, MAX_SHARES_PER_CHANNEL, ShareAudio, ShareInfo, ShareSource,
    ShareStopReason, UserId,
};

use crate::rights::Ownership;

/// Raison de l'arrêt d'un partage demandé par `stop_share` : par le
/// partageur, ou par un admin (F124).
pub(crate) fn stop_reason(ownership: Ownership) -> ShareStopReason {
    match ownership {
        Ownership::Own => ShareStopReason::Stopped,
        Ownership::Others => ShareStopReason::StoppedByAdmin,
    }
}

/// Demande de partage ou de spectateur refusée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum ShareError {
    /// Déjà en train de partager.
    #[error("partage déjà en cours")]
    AlreadySharing,
    /// Le canal porte déjà le maximum de partages.
    #[error("trop de partages dans le canal")]
    LimitReached,
    /// Partage inconnu, ou le sien quand on veut le regarder.
    #[error("partage introuvable")]
    NotFound,
    /// Le spectateur n'est pas dans le canal vocal du partage.
    #[error("pas dans le canal du partage")]
    OutsideChannel,
}

impl From<ShareError> for ErrorCode {
    fn from(error: ShareError) -> Self {
        match error {
            ShareError::AlreadySharing | ShareError::OutsideChannel => ErrorCode::InvalidState,
            ShareError::LimitReached => ErrorCode::ShareLimitReached,
            ShareError::NotFound => ErrorCode::NotFound,
        }
    }
}

/// Partages en cours et spectateurs.
#[derive(Debug, Default)]
pub(crate) struct Shares {
    /// Partages, dans l'ordre de leur annonce.
    active: Vec<ShareInfo>,
    /// Partage regardé par chaque spectateur : spectateur → partageur.
    watching: HashMap<UserId, UserId>,
}

impl Shares {
    /// Annonce le partage de `user` dans `channel`, où il est en vocal.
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

    /// Arrête le partage de `sharer` ; ses spectateurs ne regardent plus
    /// rien. `None` s'il ne partageait pas.
    pub(crate) fn stop(&mut self, sharer: UserId) -> Option<ShareInfo> {
        let index = self
            .active
            .iter()
            .position(|share| share.user_id == sharer)?;
        let share = self.active.remove(index);
        self.watching.retain(|_, watched| *watched != sharer);
        Some(share)
    }

    /// `spectator`, en vocal dans `seat`, regarde le partage de `sharer` à
    /// la place de celui qu'il regardait.
    pub(crate) fn watch(
        &mut self,
        spectator: UserId,
        seat: Option<ChannelId>,
        sharer: UserId,
    ) -> Result<(), ShareError> {
        let share = self.of(sharer).ok_or(ShareError::NotFound)?;
        if sharer == spectator {
            return Err(ShareError::NotFound);
        }
        if seat != Some(share.channel_id) {
            return Err(ShareError::OutsideChannel);
        }
        self.watching.insert(spectator, sharer);
        Ok(())
    }

    /// `spectator` ne regarde plus rien.
    pub(crate) fn unwatch(&mut self, spectator: UserId) {
        self.watching.remove(&spectator);
    }

    /// `user` quitte le vocal : son partage s'arrête et il ne regarde plus
    /// rien. Rend son partage arrêté, s'il en avait un.
    pub(crate) fn left_voice(&mut self, user: UserId) -> Option<ShareInfo> {
        self.unwatch(user);
        self.stop(user)
    }

    /// Partage de `sharer`.
    pub(crate) fn of(&self, sharer: UserId) -> Option<ShareInfo> {
        self.active
            .iter()
            .find(|share| share.user_id == sharer)
            .copied()
    }

    /// Partage regardé par `spectator`.
    #[cfg(test)]
    pub(crate) fn watched_by(&self, spectator: UserId) -> Option<UserId> {
        self.watching.get(&spectator).copied()
    }

    /// Tous les partages en cours, dans l'ordre de leur annonce.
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

    /// F118 : 3 partages au plus par canal, un seul par utilisateur.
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
            "autre canal, autre limite"
        );
        assert!(shares.stop(user(2)).is_some());
        assert!(start(&mut shares, 5, 10).is_ok(), "une place s'est libérée");
        assert_eq!(
            ErrorCode::from(ShareError::LimitReached),
            ErrorCode::ShareLimitReached
        );
    }

    /// F120 : on regarde un seul partage, de son propre canal, jamais le sien.
    #[test]
    fn spectators_watch_one_share_of_their_channel() {
        let mut shares = Shares::default();
        start(&mut shares, 1, 10).unwrap();
        start(&mut shares, 2, 10).unwrap();
        start(&mut shares, 3, 11).unwrap();
        let seat = Some(channel(10));
        assert_eq!(
            shares.watch(user(9), seat, user(7)),
            Err(ShareError::NotFound)
        );
        assert_eq!(
            shares.watch(user(1), seat, user(1)),
            Err(ShareError::NotFound)
        );
        assert_eq!(
            shares.watch(user(9), seat, user(3)),
            Err(ShareError::OutsideChannel)
        );
        assert_eq!(
            shares.watch(user(9), None, user(1)),
            Err(ShareError::OutsideChannel)
        );
        shares.watch(user(9), seat, user(1)).unwrap();
        shares.watch(user(9), seat, user(2)).unwrap();
        assert_eq!(shares.watched_by(user(9)), Some(user(2)), "bascule");
        shares.unwatch(user(9));
        assert_eq!(shares.watched_by(user(9)), None);
    }

    /// F124 : un partage arrêté n'a plus de spectateurs ; quitter le vocal
    /// arrête son partage et ce qu'on regardait.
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
