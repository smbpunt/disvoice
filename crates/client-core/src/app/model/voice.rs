//! Vocal : rejoindre et quitter (F07), micro et casque (F21), qui parle
//! (F25), volume par utilisateur (F24), état du transport vocal, et ce que
//! doit faire la chaîne audio (pilotée par le moteur).

use disvoice_protocol::{Bitrate, ChannelId, ClientMessage, SpeakingState, UserId};

use super::super::command::{Command, Purpose};
use super::super::describe;
use super::super::panels::{Panel, UserCard};
use super::super::states::ServerStates;
use super::AppModel;
use crate::audio::{AudioSettings, MuteState};
use crate::servers::{ConnectionStatus, RequestError, ServerId, VoiceStatus};

/// Ce que doit faire la chaîne audio quand elle doit tourner.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AudioPlan {
    /// Réglages, avec les volumes du serveur du vocal actif.
    pub(crate) settings: AudioSettings,
    /// Débit du canal vocal actif (F26), ou par défaut.
    pub(crate) bitrate: Bitrate,
}

impl AppModel {
    /// Rejoint un canal vocal du serveur affiché et l'affiche (F07).
    pub(super) fn join_voice(
        &mut self,
        channel: ChannelId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(server) = self.selected else {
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
        let mut commands = self.select_channel(channel, states);
        if states.active_voice() != Some((server, channel)) {
            self.voice_links
                .insert(server, VoiceStatus::Joining(channel));
            commands.push(Command::JoinVoice { server, channel });
        }
        commands
    }

    /// Raccroche.
    pub(super) fn leave_voice(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        match states.active_voice() {
            Some(_) => vec![Command::LeaveVoice],
            None => Vec::new(),
        }
    }

    /// Micro coupé ou ouvert ; avec le casque coupé, rouvre tout (F21).
    pub(super) fn toggle_mic(&mut self) -> Vec<Command> {
        let mute = match self.prefs.audio.mute {
            MuteState::Open => MuteState::MicMuted,
            MuteState::MicMuted | MuteState::Deafened => MuteState::Open,
        };
        self.muted_before_deafen = false;
        self.set_mute(mute)
    }

    /// Casque coupé (micro compris) ou rouvert, en retrouvant l'état du
    /// micro d'avant (F21).
    pub(super) fn toggle_deafen(&mut self) -> Vec<Command> {
        let mute = match self.prefs.audio.mute {
            MuteState::Deafened if self.muted_before_deafen => MuteState::MicMuted,
            MuteState::Deafened => MuteState::Open,
            current @ (MuteState::Open | MuteState::MicMuted) => {
                self.muted_before_deafen = current == MuteState::MicMuted;
                MuteState::Deafened
            }
        };
        self.set_mute(mute)
    }

    fn set_mute(&mut self, mute: MuteState) -> Vec<Command> {
        self.prefs.audio.mute = mute;
        vec![self.save_audio()]
    }

    /// Fiche d'un utilisateur en ligne du serveur affiché (F24).
    pub(super) fn open_user(&mut self, user: UserId, states: &dyn ServerStates) -> Vec<Command> {
        let Some(server) = self.selected else {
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
                self.notice = Some(format!(
                    "Canal vocal refusé : {}",
                    describe::refusal(code, self.zone)
                ));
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
    /// le test du micro des réglages ; sinon les réglages, les volumes du
    /// serveur du vocal et le débit de son canal (F26).
    pub(crate) fn audio_plan(&self, states: &dyn ServerStates) -> Option<AudioPlan> {
        let voice = states.active_voice();
        let testing = matches!(self.panel, Some(Panel::Settings(_)));
        if voice.is_none() && !testing {
            return None;
        }
        let address = voice
            .and_then(|(server, _)| self.slot(server))
            .map(|slot| &slot.saved.address);
        let bitrate = voice
            .and_then(|(server, channel)| states.state(server)?.channel_bitrate(channel))
            .unwrap_or(Bitrate::DEFAULT);
        Some(AudioPlan {
            settings: self.prefs.engine_settings(address),
            bitrate,
        })
    }

    /// Le gestionnaire refuse de rejoindre le canal (serveur arrêté…).
    pub(crate) fn join_failed(&mut self, server: ServerId, error: &RequestError) {
        self.voice_links.remove(&server);
        self.notice = Some(format!(
            "Vocal impossible : {}",
            describe::request_error(error, self.zone)
        ));
    }

    /// La chaîne audio s'est arrêtée : on ne parle plus, plus de niveau.
    pub(crate) fn audio_stopped(&mut self) {
        self.speaking = SpeakingState::Silent;
        self.level = None;
    }

    /// Échec de la chaîne audio (périphérique absent, accès refusé…).
    pub(crate) fn audio_failed(&mut self, error: &crate::audio::AudioError) {
        self.notice = Some(format!("Audio indisponible : {error}"));
    }
}
