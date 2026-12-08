//! Vocal : rejoindre et quitter (F07), micro et casque (F21) et leur état
//! annoncé au serveur (F140), qui parle (F25), volume par utilisateur
//! (F24) et volume des voix (F182), état du transport vocal, sons
//! d'interface de mes gestes (F58, F137) et ce que doit faire la chaîne
//! audio (pilotée par le moteur).

use disvoice_protocol::{Bitrate, ChannelId, ClientMessage, SelfVoice, SpeakingState, UserId};

use super::super::command::{Command, Purpose};
use super::super::panels::{Panel, UserCard};
use super::super::states::ServerStates;
use super::super::voice_volume::audible_volumes;
use super::alerts::cue_allowed;
use super::{AppModel, Pane};
use crate::audio::{AdminMute, AudioSettings, CueKind, MuteState};
use crate::i18n::{ConnectionText, ErrorText, Translated, VoiceText};
use crate::servers::{ConnectionStatus, RequestError, ServerId, VoiceStatus};
use crate::state::ServerState;

/// Ce que doit faire la chaîne audio quand elle doit tourner.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AudioPlan {
    /// Réglages, avec les volumes du serveur du vocal actif.
    pub(crate) settings: AudioSettings,
    /// Débit du canal vocal actif (F26), ou par défaut.
    pub(crate) bitrate: Bitrate,
    /// Micro coupé par un admin sur le serveur du vocal actif (F108).
    pub(crate) admin_mute: AdminMute,
}

impl AppModel {
    /// Rejoint un canal vocal du serveur affiché et montre sa vue d'appel
    /// (F07, F181) ; déjà rejoint, ramène seulement la vue d'appel (F184).
    pub(super) fn join_voice(
        &mut self,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let is_voice = states
            .state(server)
            .is_some_and(|state| state.channel_bitrate(channel).is_some());
        let stopped = self
            .slot(server)
            .is_none_or(|slot| matches!(slot.status, ConnectionStatus::Stopped(_)));
        if !is_voice || stopped {
            return Vec::new();
        }
        let joining = states.active_voice() != Some((server, channel));
        if joining {
            self.voice_links
                .insert(server, VoiceStatus::Joining(channel));
        }
        if let Some(slot) = self.slot_mut(server) {
            slot.show(channel, Pane::Call);
        }
        let mut commands = self.refresh_current(states);
        if joining {
            commands.push(Command::JoinVoice { server, channel });
            commands.extend(self.cue_command(CueKind::Joined));
        }
        commands
    }

    /// Raccroche ; le son de départ part avant que la chaîne ne s'arrête.
    pub(super) fn leave_voice(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        match states.active_voice() {
            Some(_) => self
                .cue_command(CueKind::Left)
                .into_iter()
                .chain([Command::LeaveVoice])
                .collect(),
            None => Vec::new(),
        }
    }

    /// Son d'interface, s'il doit être joué : « Sons d'interface » coché,
    /// casque ouvert sauf pour « Casque coupé » (F138).
    pub(super) fn cue_command(&self, kind: CueKind) -> Option<Command> {
        let audio = &self.prefs.audio;
        cue_allowed(kind, audio.cues, audio.mute).then_some(Command::Cue(kind))
    }

    /// Micro coupé ou ouvert ; avec le casque coupé, rouvre tout (F21).
    /// Sans effet ni son tant qu'un admin a coupé le micro (F109) : le
    /// réglage local changerait sans que rien ne se voie. Joue « Micro
    /// coupé » ou « Micro rétabli », au clic comme au raccourci (F137).
    pub(super) fn toggle_mic(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if server_muted(states) {
            return Vec::new();
        }
        let (mute, cue) = match self.prefs.audio.mute {
            MuteState::Open => (MuteState::MicMuted, CueKind::MicMuted),
            MuteState::MicMuted | MuteState::Deafened => (MuteState::Open, CueKind::MicUnmuted),
        };
        self.muted_before_deafen = false;
        self.set_mute(mute, cue)
    }

    /// Casque coupé (micro compris) ou rouvert, en retrouvant l'état du
    /// micro d'avant (F21). Joue « Casque coupé » ou « Casque rétabli »
    /// (F137).
    pub(super) fn toggle_deafen(&mut self) -> Vec<Command> {
        let (mute, cue) = match self.prefs.audio.mute {
            MuteState::Deafened if self.muted_before_deafen => {
                (MuteState::MicMuted, CueKind::Undeafened)
            }
            MuteState::Deafened => (MuteState::Open, CueKind::Undeafened),
            current @ (MuteState::Open | MuteState::MicMuted) => {
                self.muted_before_deafen = current == MuteState::MicMuted;
                (MuteState::Deafened, CueKind::Deafened)
            }
        };
        self.set_mute(mute, cue)
    }

    /// Nouvel état du micro et du casque, enregistré, puis son de la
    /// bascule, décidé avec le nouvel état : le moteur le donne à la
    /// chaîne audio avant de jouer le son.
    fn set_mute(&mut self, mute: MuteState, cue: CueKind) -> Vec<Command> {
        self.prefs.audio.mute = mute;
        let mut commands = vec![self.save_audio()];
        commands.extend(self.cue_command(cue));
        commands
    }

    /// Micro et casque à annoncer au serveur (F140) : `join_voice`, puis
    /// `set_self_voice` à chaque bascule, reconnexion comprise. Le moteur
    /// le donne au gestionnaire de serveurs après chaque changement.
    pub(crate) fn self_voice(&self) -> SelfVoice {
        match self.prefs.audio.mute {
            MuteState::Open => SelfVoice::Open,
            MuteState::MicMuted => SelfVoice::Muted,
            MuteState::Deafened => SelfVoice::Deafened,
        }
    }

    /// Fiche d'un utilisateur en ligne du serveur affiché (F24).
    pub(super) fn open_user(&mut self, user: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected() else {
            return Vec::new();
        };
        let known = states
            .state(server)
            .is_some_and(|state| state.users().iter().any(|online| online.user_id == user));
        if known {
            self.panel = Some(Panel::User(UserCard { server, user }));
        }
        Vec::new()
    }

    /// Le transport vocal d'un serveur change d'état. Une fois connecté, un
    /// début de parole en cours est annoncé (F25).
    pub(crate) fn voice_changed(
        &mut self,
        server: ServerId,
        status: &VoiceStatus,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.voice_links.insert(server, status.clone());
        match status {
            VoiceStatus::Refused(_, code) => {
                let zone = self.zone;
                self.notice = Some(Translated::new(|lang| {
                    let reason = ConnectionText::Refusal(code.clone(), zone).text(lang);
                    VoiceText::Refused(reason).text(lang)
                }));
                Vec::new()
            }
            VoiceStatus::Connected(_) if self.speaking == SpeakingState::Speaking => {
                self.announce_speaking(states)
            }
            VoiceStatus::Joining(_)
            | VoiceStatus::Connected(_)
            | VoiceStatus::Interrupted(_)
            | VoiceStatus::Unreachable(_)
            | VoiceStatus::Left => Vec::new(),
        }
    }

    /// L'activation vocale détecte un début ou une fin de parole (F25).
    pub(crate) fn speaking_changed(
        &mut self,
        speaking: SpeakingState,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.speaking == speaking {
            return Vec::new();
        }
        self.speaking = speaking;
        self.announce_speaking(states)
    }

    /// Annonce l'état de parole au serveur du vocal actif.
    fn announce_speaking(&self, states: &dyn ServerStates) -> Vec<Command> {
        let Some((server, _)) = states.active_voice() else {
            return Vec::new();
        };
        vec![Command::Request {
            server,
            message: ClientMessage::SetSpeaking {
                state: self.speaking,
            },
            purpose: Purpose::Speaking,
        }]
    }

    /// Ce que doit faire la chaîne audio : rien hors du vocal, sauf pendant
    /// le test du micro de l'onglet audio des réglages ; sinon les réglages,
    /// les volumes du serveur du vocal, multipliés par le volume des voix
    /// (F182), et le débit de son canal (F26).
    pub(crate) fn audio_plan(&self, states: &dyn ServerStates) -> Option<AudioPlan> {
        let voice = states.active_voice();
        if voice.is_none() && !self.wants_level() {
            return None;
        }
        let address = voice
            .and_then(|(server, _)| self.slot(server))
            .map(|slot| &slot.saved.address);
        let bitrate = voice
            .and_then(|(server, channel)| states.state(server)?.channel_bitrate(channel))
            .unwrap_or(Bitrate::DEFAULT);
        // Volume des voix (F182) : multiplié ici, la chaîne audio reçoit
        // des volumes par utilisateur comme avant. Tous les utilisateurs en
        // ligne du serveur sont réglés, pas seulement ceux du canal : une
        // voix qui arrive avant son `VoiceJoined` est déjà atténuée.
        let present = voice
            .and_then(|(server, channel)| Some(audible_users(states.state(server)?, channel)))
            .unwrap_or_default();
        let mut settings = self.prefs.engine_settings(address);
        settings.user_volumes =
            audible_volumes(&settings.user_volumes, &present, self.prefs.voice_volume);
        Some(AudioPlan {
            settings,
            bitrate,
            admin_mute: if server_muted(states) {
                AdminMute::Muted
            } else {
                AdminMute::Free
            },
        })
    }

    /// Le gestionnaire refuse de rejoindre le canal (serveur arrêté…) : la
    /// vue d'appel laisse place au chat.
    pub(crate) fn join_failed(
        &mut self,
        server: ServerId,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.voice_links.remove(&server);
        let zone = self.zone;
        self.notice = Some(Translated::new(|lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            VoiceText::JoinFailed(reason).text(lang)
        }));
        self.follow_voice(states)
    }

    /// La chaîne audio s'est arrêtée : on ne parle plus, plus de niveau.
    pub(crate) fn audio_stopped(&mut self) {
        self.speaking = SpeakingState::Silent;
        self.level = None;
        self.mic_test_changed(crate::audio::MicTestPhase::Idle);
        self.noise_status_changed(crate::audio::NoiseStatus::AsChosen);
    }

    /// Échec de la chaîne audio (périphérique absent, accès refusé…).
    pub(crate) fn audio_failed(&mut self, error: &crate::audio::AudioError) {
        self.notice = Some(Translated::new(|lang| {
            VoiceText::AudioFailed(ErrorText::Audio(error).text(lang)).text(lang)
        }));
    }
}

/// Mon micro est-il coupé par un admin sur le serveur du vocal actif
/// (F108) ?
pub(crate) fn server_muted(states: &dyn ServerStates) -> bool {
    states
        .active_voice()
        .and_then(|(server, _)| states.state(server))
        .is_some_and(|state| state.is_server_muted(state.user_id()))
}

/// Utilisateurs que le volume des voix doit régler (F182) : ceux en ligne
/// sur le serveur et ceux du canal vocal, même pas encore annoncés en ligne.
fn audible_users(state: &ServerState, channel: ChannelId) -> Vec<UserId> {
    let mut users: Vec<UserId> = state.users().iter().map(|user| user.user_id).collect();
    users.extend(state.voice_participants(channel));
    users
}
