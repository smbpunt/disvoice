//! Partage d'écran côté interface (F117–F125, F129) : partage émis (choix
//! de la source, annonce, indicateur permanent, arrêt), partage regardé (un
//! seul à la fois, bascule) et refus du serveur en clair. Le serveur décide
//! de tout ; ce module tient l'état affiché et rend les effets que la
//! chaîne de partage du moteur exécute ([`ShareCommand`]). Les réponses du
//! serveur et de la chaîne sont dans `share_events` ; où le partage est
//! regardé (panneau, fenêtre, plein écran), dans `share_viewer`.

use disvoice_protocol::{ChannelId, ClientMessage, ShareAudio, ShareSource, UserId};

use super::super::command::{Command, Purpose, ShareCommand, ShareRequest};
use super::super::intent::ShareIntent;
use super::super::states::ServerStates;
use super::super::viewer_window::WindowPlacement;
use super::AppModel;
use super::share_viewer::ViewerPlace;
use crate::media::{
    Definition, PickError, SendState, ShareQuality, ShareSupport, Smoothness, SourceOption,
};
use crate::servers::{ServerId, VoiceStatus};
use crate::state::ServerState;

/// Où vit la session `screen` : serveur et canal vocal actif.
pub(crate) type Place = (ServerId, ChannelId);

/// Partage émis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outgoing {
    /// Rien.
    Idle,
    /// Sélecteur de source ouvert.
    Picker(PickerStage),
    /// Source ouverte, `start_share` envoyé : on attend l'`ack`.
    Announcing {
        source: ShareSource,
        audio: ShareAudio,
    },
    /// Annoncé et relié à la session : l'image part (F117).
    Live {
        source: ShareSource,
        audio: ShareAudio,
        /// Images clés trop grosses pour le plafond du serveur (F125).
        too_large: bool,
    },
}

/// Étape du sélecteur de source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PickerStage {
    /// Liste des sources demandée au système.
    Loading,
    /// Sources du sélecteur dessiné par le client (Windows).
    List(Vec<SourceOption>),
    /// Le système a son propre sélecteur (macOS), pas encore ouvert : la
    /// qualité peut encore changer (F121).
    SystemReady,
    /// Source en cours d'ouverture ; `system` : choisie dans le sélecteur
    /// du système (macOS), encore ouvert.
    Opening { system: bool },
}

/// Partage regardé : un seul à la fois (F120).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watching {
    /// Rien.
    None,
    /// `watch_share` envoyé ; `previous` : partage regardé avant, repris
    /// si le serveur refuse.
    Requested {
        sharer: UserId,
        previous: Option<UserId>,
    },
    /// Accepté : l'image est décodée et montrée.
    Viewing { sharer: UserId },
}

impl Watching {
    /// Partage demandé ou regardé.
    pub(crate) fn sharer(self) -> Option<UserId> {
        match self {
            Self::None => None,
            Self::Requested { sharer, .. } | Self::Viewing { sharer } => Some(sharer),
        }
    }
}

/// Réponse de la chaîne de partage du moteur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ShareEvent {
    /// Sources du sélecteur du client, ou `None` : le système a le sien.
    Listed(Option<Vec<SourceOption>>),
    /// Source ouverte et capture démarrée, ou échec du choix.
    Opened(Result<(ShareSource, ShareAudio), PickError>),
    /// Le partage annoncé n'a pas pu être relié à la session.
    BeginFailed(String),
    /// Le partage accepté ne peut pas être décodé ni montré.
    ViewFailed(String),
    /// La source partagée s'est arrêtée d'elle-même (fenêtre fermée).
    SourceEnded,
    /// Nouvel état d'envoi du partage émis (F125).
    SendState(SendState),
    /// La session `screen` est établie.
    SessionUp,
    /// La session `screen` est perdue (ICE, réponse SDP inacceptable).
    SessionLost,
    /// Un décodeur existe-t-il (F129) ? Sinon, regarder est impossible.
    WatchSupport(bool),
}

/// Réouvertures de la session d'affilée pour un partage regardé.
pub(crate) const MAX_RETRIES: u32 = 3;

/// État du partage d'écran.
#[derive(Debug, Clone)]
pub(crate) struct ShareModel {
    /// Partager est-il possible sur ce système (F129) ?
    pub(crate) support: ShareSupport,
    /// Un décodeur existe-t-il ? Sinon, regarder est impossible aussi.
    pub(crate) can_watch: bool,
    /// Qualité choisie dans le sélecteur (F121).
    pub(crate) quality: ShareQuality,
    pub(crate) outgoing: Outgoing,
    pub(crate) watching: Watching,
    /// Où est regardé le partage : panneau, fenêtre ou plein écran (F154).
    pub(crate) viewer: ViewerPlace,
    /// Dernière place de la fenêtre du partage, gardée à sa fermeture.
    pub(crate) window_moved: Option<WindowPlacement>,
    /// Lieu de la session `screen`, tant qu'elle peut servir.
    pub(crate) place: Option<Place>,
    /// Réouvertures de la session depuis la dernière établie.
    pub(crate) retries: u32,
}

impl Default for ShareModel {
    fn default() -> Self {
        Self {
            support: ShareSupport::Unavailable(crate::media::UnavailableReason::NotSupported),
            can_watch: false,
            quality: ShareQuality::default(),
            outgoing: Outgoing::Idle,
            watching: Watching::None,
            viewer: ViewerPlace::Panel,
            window_moved: None,
            place: None,
            retries: 0,
        }
    }
}

impl ShareModel {
    /// Le sélecteur de source est ouvert.
    pub(crate) fn picker_open(&self) -> bool {
        matches!(self.outgoing, Outgoing::Picker(_))
    }

    /// Définition et rythme peuvent encore changer (F121) : la source
    /// n'est pas encore choisie.
    pub(crate) fn quality_open(&self) -> bool {
        matches!(
            self.outgoing,
            Outgoing::Picker(
                PickerStage::Loading | PickerStage::List(_) | PickerStage::SystemReady
            )
        )
    }
}

/// Requête du partage d'écran.
pub(super) fn request(server: ServerId, message: ClientMessage, why: ShareRequest) -> Command {
    Command::Request {
        server,
        message,
        purpose: Purpose::Share(why),
    }
}

/// Partage de `sharer` en cours dans `channel` ?
pub(super) fn shares_in(state: &ServerState, channel: ChannelId, sharer: UserId) -> bool {
    state
        .shares()
        .iter()
        .any(|share| share.user_id == sharer && share.channel_id == channel)
}

impl AppModel {
    /// Disponibilité du partage sur ce système (F129), donnée au lancement.
    pub(crate) fn set_share_support(&mut self, support: ShareSupport, can_watch: bool) {
        self.share.support = support;
        self.share.can_watch = can_watch;
    }

    /// Vocal actif où partager ou regarder : canal rejoint, serveur
    /// connecté et liaison vocale établie.
    pub(crate) fn voice_place(&self, states: &dyn ServerStates) -> Option<Place> {
        let (server, channel) = states.active_voice()?;
        let online = self.slot(server).is_some_and(super::Slot::is_online);
        (online && self.voice_linked(server, channel)).then_some((server, channel))
    }

    /// Liaison vocale établie dans ce canal : on peut y regarder.
    pub(crate) fn voice_linked(&self, server: ServerId, channel: ChannelId) -> bool {
        self.voice_links.get(&server) == Some(&VoiceStatus::Connected(channel))
    }

    pub(super) fn share_intent(
        &mut self,
        action: ShareIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            ShareIntent::Open => self.open_picker(states),
            ShareIntent::Pick(index) => self.pick_source(index),
            ShareIntent::OpenSystemPicker => self.open_system_picker(),
            ShareIntent::ToggleDefinition => {
                if self.share.quality_open() {
                    let definition = &mut self.share.quality.definition;
                    *definition = match definition {
                        Definition::FullHd => Definition::Source,
                        Definition::Source => Definition::FullHd,
                    };
                }
                Vec::new()
            }
            ShareIntent::ToggleSmoothness => {
                if self.share.quality_open() {
                    let smoothness = &mut self.share.quality.smoothness;
                    *smoothness = match smoothness {
                        Smoothness::Standard => Smoothness::Fluid,
                        Smoothness::Fluid => Smoothness::Standard,
                    };
                }
                Vec::new()
            }
            ShareIntent::CancelPicker => self.cancel_picker(),
            ShareIntent::Stop => self.stop_own_share(states),
            ShareIntent::Watch(sharer) => self.watch(sharer, states),
            ShareIntent::StopWatching => self.stop_watching(),
            ShareIntent::StopOther(user) => self.stop_other(user, states),
            ShareIntent::ToggleFullscreen
            | ShareIntent::ExitFullscreen
            | ShareIntent::OpenWindow
            | ShareIntent::BringBack => {
                self.move_viewer(action);
                Vec::new()
            }
        }
    }

    /// « Partager » (F117) : seulement dans un vocal établi, sur un
    /// système qui le permet (F129). Le serveur juge du reste.
    fn open_picker(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if let ShareSupport::Unavailable(reason) = self.share.support {
            self.notice = Some(format!("Partage d'écran indisponible : {reason}"));
            return Vec::new();
        }
        if self.share.outgoing != Outgoing::Idle {
            return Vec::new();
        }
        let Some(place) = self.voice_place(states) else {
            self.notice = Some("Rejoignez un canal vocal pour partager votre écran".into());
            return Vec::new();
        };
        self.share.place = Some(place);
        self.share.outgoing = Outgoing::Picker(PickerStage::Loading);
        vec![Command::Share(ShareCommand::ListSources)]
    }

    fn pick_source(&mut self, index: usize) -> Vec<Command> {
        let Outgoing::Picker(PickerStage::List(sources)) = &self.share.outgoing else {
            return Vec::new();
        };
        let Some(key) = sources.get(index).map(|source| source.key) else {
            return Vec::new();
        };
        self.share.outgoing = Outgoing::Picker(PickerStage::Opening { system: false });
        vec![Command::Share(ShareCommand::Open {
            choice: Some(key),
            quality: self.share.quality,
        })]
    }

    /// Ouvre le sélecteur du système avec la qualité choisie.
    fn open_system_picker(&mut self) -> Vec<Command> {
        if self.share.outgoing != Outgoing::Picker(PickerStage::SystemReady) {
            return Vec::new();
        }
        self.share.outgoing = Outgoing::Picker(PickerStage::Opening { system: true });
        vec![Command::Share(ShareCommand::Open {
            choice: None,
            quality: self.share.quality,
        })]
    }

    /// Sélecteur fermé ; une source en cours d'ouverture sera lâchée, même
    /// choisie plus tard dans le sélecteur du système (sa réponse est
    /// écartée) : l'utilisateur n'est jamais bloqué derrière le voile.
    pub(super) fn cancel_picker(&mut self) -> Vec<Command> {
        let Outgoing::Picker(stage) = &self.share.outgoing else {
            return Vec::new();
        };
        let opening = matches!(stage, PickerStage::Opening { .. });
        self.share.outgoing = Outgoing::Idle;
        if opening {
            vec![Command::Share(ShareCommand::Discard)]
        } else {
            Vec::new()
        }
    }

    /// « Arrêter » (F124) : la capture s'arrête tout de suite, le serveur
    /// est prévenu.
    pub(super) fn stop_own_share(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let local = match self.share.outgoing {
            Outgoing::Announcing { .. } => ShareCommand::Discard,
            Outgoing::Live { .. } => ShareCommand::StopSending,
            Outgoing::Idle | Outgoing::Picker(_) => return Vec::new(),
        };
        self.share.outgoing = Outgoing::Idle;
        let mut commands = vec![Command::Share(local)];
        // `stop_share` seulement si le serveur est synchronisé.
        let server = self.share.place.map(|(server, _)| server);
        if let Some((server, state)) = server.and_then(|id| Some((id, states.state(id)?))) {
            let stop = ClientMessage::StopShare {
                user_id: state.user_id(),
            };
            commands.push(request(server, stop, ShareRequest::Stop));
        }
        commands
    }

    /// « Regarder » (F120) : un partage du canal vocal où l'on est ; il
    /// remplace celui qu'on regardait.
    fn watch(&mut self, sharer: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, channel)) = self.voice_place(states) else {
            self.notice = Some("Rejoignez le canal vocal du partage pour le regarder".into());
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        let mine = sharer == state.user_id();
        if !self.share.can_watch || mine || !shares_in(state, channel, sharer) {
            return Vec::new();
        }
        if self.share.watching.sharer() == Some(sharer) {
            return Vec::new();
        }
        let previous = match self.share.watching {
            Watching::Viewing { sharer } => Some(sharer),
            Watching::Requested { previous, .. } => previous,
            Watching::None => None,
        };
        self.share.place = Some((server, channel));
        self.share.watching = Watching::Requested { sharer, previous };
        self.share.retries = 0;
        vec![Command::Share(ShareCommand::RequestWatch {
            server,
            sharer,
        })]
    }

    fn stop_watching(&mut self) -> Vec<Command> {
        let Some((server, _)) = self.share.place else {
            return Vec::new();
        };
        if self.share.watching == Watching::None {
            return Vec::new();
        }
        self.unwatched();
        vec![
            Command::Share(ShareCommand::Unwatch),
            request(server, ClientMessage::UnwatchShare, ShareRequest::Unwatch),
        ]
    }

    /// Plus rien de regardé : la fenêtre du partage et le plein écran se
    /// ferment (F154).
    pub(super) fn unwatched(&mut self) {
        self.share.watching = Watching::None;
        self.share.viewer = ViewerPlace::Panel;
    }

    /// Arrêt du partage d'un autre par un admin (F124), depuis la liste du
    /// serveur affiché ; le serveur reste seul juge du droit.
    fn stop_other(&mut self, user: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected else {
            return Vec::new();
        };
        let Some(state) = states.state(server) else {
            return Vec::new();
        };
        if user == state.user_id() {
            return self.stop_own_share(states);
        }
        let known = state.shares().iter().any(|share| share.user_id == user);
        if state.role() != disvoice_protocol::Role::Admin || !known {
            return Vec::new();
        }
        let message = ClientMessage::StopShare { user_id: user };
        vec![request(server, message, ShareRequest::StopOther)]
    }
}
