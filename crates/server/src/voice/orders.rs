//! Ordres de modération vocale et de partage passés à la tâche du vocal,
//! et leur exécution par le relais.

use disvoice_protocol::{
    ChannelId, ErrorCode, ServerMute, ShareAudio, ShareInfo, ShareSource, ShareStopReason, UserId,
    VoiceState,
};

use super::mutes::MuteRevision;
use super::presence::Participant;
use super::relay::Relay;

/// Geste d'un admin sur le vocal d'un utilisateur, déjà autorisé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Moderation {
    /// Coupe ou rétablit son micro (F108).
    Mute(UserId, ServerMute, MuteRevision),
    /// Le déplace vers ce canal, en invité ou non (F110).
    Move {
        /// Utilisateur déplacé.
        user: UserId,
        /// Canal vocal de destination.
        channel: ChannelId,
        /// Invité d'un canal réservé.
        guest: bool,
    },
    /// Le sort du vocal (F111).
    Remove(UserId),
}

/// Demande sur les partages annoncés, droits déjà vérifiés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareOrder {
    /// Annonce un partage dans ce canal.
    Start {
        /// Partageur.
        who: Participant,
        /// Son canal vocal, où le droit a été vérifié.
        channel: ChannelId,
        /// Écran ou fenêtre.
        source: ShareSource,
        /// Avec ou sans son.
        audio: ShareAudio,
    },
    /// Arrête ces partages, pour cette raison.
    Stop(Vec<UserId>, ShareStopReason),
    /// Arrête un partage précis ; `not_found` s'il n'existe pas.
    StopOne(UserId, ShareStopReason),
    /// Regarde ce partage.
    Watch(Participant, UserId),
    /// Ne regarde plus rien.
    Unwatch(Participant),
}

/// Ce que le vocal montre d'un coup : présences et partages en cours.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct VoiceSnapshot {
    /// Présences, par utilisateur croissant.
    pub(crate) states: Vec<VoiceState>,
    /// Partages, dans l'ordre de leur annonce.
    pub(crate) shares: Vec<ShareInfo>,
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
        ShareOrder::Stop(sharers, reason) => {
            relay.stop_shares(&sharers, reason);
            Ok(())
        }
        ShareOrder::StopOne(sharer, reason) => relay.stop_share(sharer, reason),
        ShareOrder::Watch(who, sharer) => relay.watch(who, sharer),
        ShareOrder::Unwatch(who) => {
            relay.unwatch(who);
            Ok(())
        }
    }
}
