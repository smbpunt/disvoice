//! Événements → sons et bandeau (F134 à F138), règle pure : pour un
//! message d'un serveur et ce que je sais (moi, mon canal vocal), quel son
//! jouer et quel texte mettre dans le bandeau rouge. Ce qui me vise
//! (cible) donne un son et un bandeau, où que je sois ; ce qui arrive à un
//! autre participant de mon canal vocal (témoin) donne le même son, sans
//! bandeau ; rien pour le reste. Un son précis remplace celui d'arrivée ou
//! de départ. Textes : tableau du § 2 de `SPEC-V1.3.md`, mot pour mot.

use std::collections::HashMap;

use disvoice_protocol::{
    BanExpiry, ChannelId, ChannelInfo, Role, ServerMessage, ServerMute, ShareInfo, ShareStopReason,
    UserId, VoiceJoinReason, VoiceLeaveReason,
};

use super::super::time::TimeZoneChoice;
use crate::audio::{CueKind, MuteState, Toggle};
use crate::servers::{ServerId, StopReason};
use crate::state::ServerState;

/// Ce qu'un événement donne : un son, un texte de bandeau, les deux ou
/// rien.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Alert {
    pub(crate) cue: Option<CueKind>,
    pub(crate) banner: Option<String>,
}

impl Alert {
    /// Son seul : un témoin ne voit rien (F136).
    fn cue(kind: CueKind) -> Self {
        Self {
            cue: Some(kind),
            banner: None,
        }
    }

    /// Son et bandeau : une action d'un admin qui me vise (F134, F135).
    fn target(kind: CueKind, banner: String) -> Self {
        Self {
            cue: Some(kind),
            banner: Some(banner),
        }
    }
}

/// Ce que le modèle retient entre deux messages pour les bandeaux (F134).
#[derive(Debug, Clone, Default)]
pub(crate) struct AlertMemory {
    /// Dernier canal vocal où j'étais, et son nom.
    pub(crate) room: Option<(ServerId, ChannelId, String)>,
    /// Serveur où mon jeton admin est envoyé, sans réponse encore.
    pub(crate) redeeming: Option<ServerId>,
    /// Déplacé dans un canal dont je ne sais pas encore le nom (membre
    /// invité dans un canal réservé, F110) : le bandeau attend la vue
    /// rafraîchie qui le montre.
    pub(crate) pending_move: Option<(ServerId, ChannelId)>,
    /// Mon rôle connu sur chaque serveur, avant le message en cours : le
    /// serveur annonce aussi un rôle inchangé.
    pub(crate) roles: HashMap<ServerId, Role>,
}

impl AlertMemory {
    /// Oublie le bandeau « déplacé » en attente sur ce serveur : je n'y
    /// suis plus en vocal, ou plus connecté.
    pub(crate) fn drop_move(&mut self, server: ServerId) {
        if self.pending_move.is_some_and(|(at, _)| at == server) {
            self.pending_move = None;
        }
    }

    /// Oublie tout d'un serveur retiré de la liste.
    pub(crate) fn forget(&mut self, server: ServerId) {
        self.drop_move(server);
        self.roles.remove(&server);
        if self.room.as_ref().is_some_and(|(at, ..)| *at == server) {
            self.room = None;
        }
        if self.redeeming == Some(server) {
            self.redeeming = None;
        }
    }
}

/// Ce que je sais au moment d'un message, l'état du serveur déjà mis à
/// jour par le message.
pub(crate) struct Known<'a> {
    pub(crate) state: &'a ServerState,
    /// Mon canal vocal sur ce serveur, s'il y en a un.
    pub(crate) my_channel: Option<ChannelId>,
    /// Dernier canal vocal où j'étais sur ce serveur et son nom : un canal
    /// devenu réservé a déjà disparu de l'état quand j'en sors.
    pub(crate) last_room: Option<(ChannelId, &'a str)>,
    /// J'attends la réponse à mon propre jeton admin sur ce serveur.
    pub(crate) redeeming: bool,
    /// Mon rôle avant ce message, s'il est connu.
    pub(crate) previous_role: Option<Role>,
}

impl Known<'_> {
    fn me(&self) -> UserId {
        self.state.user_id()
    }

    fn server(&self) -> String {
        self.state.name().to_string()
    }

    /// Un autre que moi, dans mon canal vocal de ce serveur ?
    fn witnessed(&self, user: UserId, channel: Option<ChannelId>) -> bool {
        user != self.me() && channel.is_some() && channel == self.my_channel
    }

    /// Nom d'un canal : celui de l'état, sinon celui gardé.
    fn channel_name(&self, channel: ChannelId) -> Option<String> {
        match (channel_info(self.state, channel), self.last_room) {
            (Some(info), _) => Some(info.name.to_string()),
            (None, Some((room, name))) if room == channel => Some(name.to_owned()),
            (None, _) => None,
        }
    }
}

/// Canal du serveur, tel que je le vois.
pub(crate) fn channel_info(state: &ServerState, channel: ChannelId) -> Option<&ChannelInfo> {
    state.channels().iter().find(|info| info.id == channel)
}

/// Un son est-il joué ? « Sons d'interface » coché, et casque ouvert, sauf
/// pour « Casque coupé » lui-même (F138).
pub(crate) fn cue_allowed(kind: CueKind, cues: Toggle, mute: MuteState) -> bool {
    cues == Toggle::On && (mute.plays() || kind.plays_when_deafened())
}

/// Son et bandeau d'un message du serveur (F134 à F136).
pub(crate) fn alert(message: &ServerMessage, known: &Known) -> Alert {
    match message {
        ServerMessage::VoiceJoined {
            user_id,
            channel_id,
            reason,
            ..
        } => joined(*user_id, *channel_id, *reason, known),
        ServerMessage::VoiceLeft {
            user_id,
            channel_id,
            reason,
        } => left(*user_id, *channel_id, *reason, known),
        ServerMessage::VoiceMoved { channel_id } => moved(*channel_id, known),
        ServerMessage::ServerMuteChanged { user_id, state } => mute(*user_id, *state, known),
        ServerMessage::ShareStarted { share } => share_started(share, known),
        ServerMessage::ShareStopped {
            user_id,
            channel_id,
            reason,
        } => share_stopped(*user_id, *channel_id, *reason, known),
        ServerMessage::RoleChanged { user_id, role } => role_changed(*user_id, *role, known),
        ServerMessage::Hello { .. }
        | ServerMessage::Welcome { .. }
        | ServerMessage::Ack { .. }
        | ServerMessage::Error { .. }
        | ServerMessage::Disconnected { .. }
        | ServerMessage::UserConnected { .. }
        | ServerMessage::UserDisconnected { .. }
        | ServerMessage::ServerRenamed { .. }
        | ServerMessage::ServerAccessChanged { .. }
        | ServerMessage::DefaultBitrateChanged { .. }
        | ServerMessage::ShareBitrateChanged { .. }
        | ServerMessage::ViewRefreshed { .. }
        | ServerMessage::LayoutChanged { .. }
        | ServerMessage::MessageCreated { .. }
        | ServerMessage::MessageEdited { .. }
        | ServerMessage::MessageDeleted { .. }
        | ServerMessage::History { .. }
        | ServerMessage::SelfVoiceChanged { .. }
        | ServerMessage::SpeakingChanged { .. }
        | ServerMessage::SdpOffer { .. }
        | ServerMessage::SdpAnswer { .. }
        | ServerMessage::IceCandidate { .. }
        | ServerMessage::VoiceTrack { .. }
        | ServerMessage::Config { .. }
        | ServerMessage::ConfigPlan { .. }
        | ServerMessage::ConfigApplied { .. } => Alert::default(),
    }
}

/// Fin de session annoncée par le serveur : expulsé ou banni (F134). La
/// page « hors ligne » ne change pas, le bandeau s'y ajoute.
pub(crate) fn stop_alert(server: &str, reason: &StopReason, zone: TimeZoneChoice) -> Alert {
    match reason {
        StopReason::Kicked => Alert::target(
            CueKind::Kicked,
            format!("Un admin de « {server} » vous a expulsé du serveur"),
        ),
        StopReason::Banned(expiry) => {
            let text = match expiry {
                BanExpiry::Permanent => {
                    format!("Un admin de « {server} » vous a banni définitivement")
                }
                BanExpiry::Until { at } => format!(
                    "Un admin de « {server} » vous a banni jusqu'au {}",
                    zone.format(*at)
                ),
            };
            Alert::target(CueKind::Banned, text)
        }
        StopReason::Removed
        | StopReason::SessionReplaced
        | StopReason::Refused(_)
        | StopReason::CertificateChanged { .. }
        | StopReason::UnsupportedVersion { .. }
        | StopReason::Unusable(_) => Alert::default(),
    }
}

/// Bandeau « déplacé » (F134).
pub(crate) fn moved_banner(server: &str, channel: &str) -> String {
    format!("Un admin de « {server} » vous a déplacé dans « {channel} »")
}

/// Déplacé par un admin (F110) : le son tout de suite ; le bandeau dès
/// que le nom du canal est connu (un canal réservé où je suis invité
/// n'arrive qu'avec la vue rafraîchie qui suit).
fn moved(channel: ChannelId, known: &Known) -> Alert {
    Alert {
        cue: Some(CueKind::MovedIn),
        banner: known
            .channel_name(channel)
            .map(|name| moved_banner(&known.server(), &name)),
    }
}

/// Arrivée dans un canal : seulement dans le mien, pour un autre que moi
/// (mon arrivée sonne à ma demande, mon déplacement par `voice_moved`).
fn joined(user: UserId, channel: ChannelId, reason: VoiceJoinReason, known: &Known) -> Alert {
    if !known.witnessed(user, Some(channel)) {
        return Alert::default();
    }
    Alert::cue(match reason {
        VoiceJoinReason::Joined => CueKind::Joined,
        VoiceJoinReason::Moved => CueKind::MovedIn,
    })
}

/// Départ d'un canal : le mien, ou celui d'un autre dans mon canal.
fn left(user: UserId, channel: ChannelId, reason: VoiceLeaveReason, known: &Known) -> Alert {
    if user == known.me() {
        return own_departure(channel, reason, known);
    }
    if !known.witnessed(user, Some(channel)) {
        return Alert::default();
    }
    Alert::cue(match reason {
        VoiceLeaveReason::Left
        | VoiceLeaveReason::Disconnected
        | VoiceLeaveReason::Restricted
        | VoiceLeaveReason::Deleted => CueKind::Left,
        VoiceLeaveReason::Moved => CueKind::MovedOut,
        VoiceLeaveReason::Removed => CueKind::Removed,
        VoiceLeaveReason::Kicked => CueKind::Kicked,
        VoiceLeaveReason::Banned => CueKind::Banned,
    })
}

/// Mon départ annoncé par le serveur. Sorti par un admin, ou canal devenu
/// réservé : son et bandeau. Un canal réservé encore connu est celui que
/// je quitte parce qu'on m'a retiré le rôle admin : « retiré le rôle
/// admin » suffit. Mon départ volontaire a déjà sonné ; expulsion et
/// bannissement sonnent à la fin de la session, déplacement à
/// `voice_moved`.
fn own_departure(channel: ChannelId, reason: VoiceLeaveReason, known: &Known) -> Alert {
    let server = known.server();
    match reason {
        VoiceLeaveReason::Removed => Alert::target(
            CueKind::Removed,
            format!("Un admin de « {server} » vous a sorti du canal vocal"),
        ),
        VoiceLeaveReason::Restricted => {
            if channel_info(known.state, channel).is_some() {
                return Alert::default();
            }
            Alert {
                cue: Some(CueKind::Removed),
                banner: known.channel_name(channel).map(|name| {
                    format!(
                        "Le canal « {name} » de « {server} » est maintenant réservé aux admins : vous avez quitté son vocal"
                    )
                }),
            }
        }
        VoiceLeaveReason::Left
        | VoiceLeaveReason::Moved
        | VoiceLeaveReason::Kicked
        | VoiceLeaveReason::Banned
        | VoiceLeaveReason::Disconnected
        | VoiceLeaveReason::Deleted => Alert::default(),
    }
}

/// Micro coupé ou rétabli par un admin (F109) : moi, où que je sois, ou un
/// participant de mon canal.
fn mute(user: UserId, state: ServerMute, known: &Known) -> Alert {
    let kind = match state {
        ServerMute::Muted => CueKind::AdminMuted,
        ServerMute::Unmuted => CueKind::AdminUnmuted,
    };
    if user != known.me() {
        let channel = known.state.voice_channel_of(user);
        let witnessed = known.witnessed(user, channel);
        return Alert {
            cue: witnessed.then_some(kind),
            banner: None,
        };
    }
    let server = known.server();
    Alert::target(
        kind,
        match state {
            ServerMute::Muted => format!(
                "Un admin de « {server} » a coupé votre micro : seul un admin peut le rétablir"
            ),
            ServerMute::Unmuted => format!("Un admin de « {server} » a rétabli votre micro"),
        },
    )
}

/// Partage démarré dans mon canal (F136).
fn share_started(share: &ShareInfo, known: &Known) -> Alert {
    Alert {
        cue: known
            .witnessed(share.user_id, Some(share.channel_id))
            .then_some(CueKind::ShareStarted),
        banner: None,
    }
}

/// Partage arrêté : seul l'arrêt par un admin sonne (F135, F136).
fn share_stopped(
    user: UserId,
    channel: ChannelId,
    reason: ShareStopReason,
    known: &Known,
) -> Alert {
    match reason {
        ShareStopReason::StoppedByAdmin if user == known.me() => Alert::target(
            CueKind::ShareStoppedByAdmin,
            format!(
                "Un admin de « {} » a arrêté votre partage d'écran",
                known.server()
            ),
        ),
        ShareStopReason::StoppedByAdmin if known.witnessed(user, Some(channel)) => {
            Alert::cue(CueKind::ShareStoppedByAdmin)
        }
        ShareStopReason::StoppedByAdmin
        | ShareStopReason::Stopped
        | ShareStopReason::LeftVoice
        | ShareStopReason::NotAllowed => Alert::default(),
    }
}

/// Mon rôle change (F134) : rien pour les autres, rien quand il ne change
/// pas vraiment, rien quand je deviens admin par mon propre jeton.
fn role_changed(user: UserId, role: Role, known: &Known) -> Alert {
    if user != known.me() || known.previous_role == Some(role) {
        return Alert::default();
    }
    let server = known.server();
    match role {
        Role::Admin if known.redeeming => Alert::default(),
        Role::Admin => Alert::target(
            CueKind::Promoted,
            format!("Un admin de « {server} » vous a nommé admin"),
        ),
        Role::Member => Alert::target(
            CueKind::Demoted,
            format!("Un admin de « {server} » vous a retiré le rôle admin"),
        ),
    }
}
