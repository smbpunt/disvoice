//! Voice: join and leave (F07), microphone and headset (F21) and their state
//! announced to the server (F140), who speaks (F25), per-user volume
//! (F24) and voices volume (F182), voice transport state, interface
//! sounds of my gestures (F58, F137) and what the audio chain must do
//! (driven by the engine).

use disvoice_protocol::{
    Bitrate, ChannelId, ClientMessage, SelfVoice, SpeakingState, SpeechRight, UserId,
};

use super::super::command::{Command, Purpose};
use super::super::states::ServerStates;
use super::super::voice_volume::audible_volumes;
use super::alerts::cue_allowed;
use super::priority::{duck, priority_right};
use super::{AppModel, Pane};
use crate::audio::{
    AdminMute, AudioSettings, CueKind, Duck, HeardShares, ListenVolume, MuteState, PriorityRight,
    UnheardSettings,
};
use crate::i18n::{ConnectionText, ErrorText, VoiceText};
use crate::servers::{ConnectionStatus, RequestError, ServerId, VoiceStatus};
use crate::state::{MicLock, ServerState};

/// What the audio chain must do when it must run.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct AudioPlan {
    /// Settings, with the volumes of the active voice's server.
    pub(crate) settings: AudioSettings,
    /// Bitrate of the active voice channel (F26), or default.
    pub(crate) bitrate: Bitrate,
    /// Microphone cut by an admin on the active voice's server (F108), or I only
    /// listen there (F605);
    /// `None` until the server confirms that I am in voice there: what it
    /// said last still holds (F109).
    pub(crate) admin_mute: Option<AdminMute>,
    /// May the priority speaker key open the microphone on the active
    /// voice's server (F431)?
    pub(crate) priority_right: PriorityRight,
    /// Whom a priority speaker of the active voice lowers (F433).
    pub(crate) duck: Duck,
    /// Watched shares that are heard, each at its volume (F463).
    pub(crate) shares: HeardShares,
    /// My own volume of the music (F526).
    pub(crate) music: ListenVolume,
    /// When to watch for a voice that nobody hears (F442, F446).
    pub(crate) unheard: UnheardSettings,
    /// Active voice channel: changing it is a new cut, microphone still
    /// closed (F444).
    pub(crate) channel: Option<(ServerId, ChannelId)>,
}

impl AppModel {
    /// Joins a voice channel of the displayed server and shows its call view
    /// (F07, F181); already joined, only brings back the call view (F184).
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

    /// Hangs up; the leaving sound goes out before the chain stops.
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

    /// Interface sound, if the rule of the sounds allows it
    /// ([`cue_allowed`]).
    pub(super) fn cue_command(&self, kind: CueKind) -> Option<Command> {
        let (switches, mute) = (&self.prefs.cues, self.prefs.audio.mute);
        cue_allowed(kind, switches, mute, self.presence.chosen).then_some(Command::Cue(kind))
    }

    /// Microphone muted or open; with the headset muted, reopens everything (F21).
    /// No effect or sound as long as an admin has cut the microphone (F109) or I
    /// only listen (F605): the local setting would change without anything showing. Plays "Microphone
    /// muted" or "Microphone restored", on click as on shortcut (F137).
    pub(super) fn toggle_mic(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if mic_lock(states).is_some() {
            return Vec::new();
        }
        let (mute, cue) = match self.prefs.audio.mute {
            MuteState::Open => (MuteState::MicMuted, CueKind::MicMuted),
            MuteState::MicMuted | MuteState::Deafened => (MuteState::Open, CueKind::MicUnmuted),
        };
        self.muted_before_deafen = false;
        self.set_mute(mute, cue)
    }

    /// Headset muted (microphone included) or reopened, restoring the previous
    /// microphone state (F21). Plays "Headset muted" or "Headset restored"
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

    /// New state of the microphone and headset, saved, then the toggle's
    /// sound, decided with the new state: the engine gives it to the
    /// audio chain before playing the sound.
    fn set_mute(&mut self, mute: MuteState, cue: CueKind) -> Vec<Command> {
        self.prefs.audio.mute = mute;
        let mut commands = vec![self.save_audio()];
        commands.extend(self.cue_command(cue));
        commands
    }

    /// Microphone and headset to announce to the server (F140): `join_voice`, then
    /// `set_self_voice` at each toggle, reconnection included. The engine
    /// gives it to the server manager after each change.
    pub(crate) fn self_voice(&self) -> SelfVoice {
        match self.prefs.audio.mute {
            MuteState::Open => SelfVoice::Open,
            MuteState::MicMuted => SelfVoice::Muted,
            MuteState::Deafened => SelfVoice::Deafened,
        }
    }

    /// A server's voice transport changes state. Once connected, a speech
    /// start in progress is announced (F25).
    pub(crate) fn voice_changed(
        &mut self,
        server: ServerId,
        status: &VoiceStatus,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.voice_links.insert(server, status.clone());
        let fresh = self.playback_link_changed(server, status, states);
        let mut commands = match status {
            VoiceStatus::Refused(_, code) => {
                let zone = self.zone;
                self.say(|lang| {
                    let reason = ConnectionText::Refusal(code.clone(), zone).text(lang);
                    VoiceText::Refused(reason)
                });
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
        };
        commands.extend(fresh);
        commands
    }

    /// Voice activation detects a start or an end of speech (F25).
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

    /// Someone may speak again, or no longer does, where they are (F605). Mine,
    /// back while I speak: my speech, refused until then, is announced.
    pub(super) fn speech_right_changed(
        &self,
        (server, user): (ServerId, UserId),
        state: SpeechRight,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mine = states.state(server).is_some_and(|my| my.user_id() == user);
        let here = states.active_voice().is_some_and(|(at, _)| at == server);
        match state {
            SpeechRight::Allowed if mine && here && self.speaking == SpeakingState::Speaking => {
                self.announce_speaking(states)
            }
            SpeechRight::Allowed | SpeechRight::ListenOnly => Vec::new(),
        }
    }

    /// Announces the speech state to the active voice's server.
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

    /// What the audio chain must do: nothing outside voice, except during
    /// the microphone test of the settings audio tab; otherwise the settings,
    /// the volumes of the voice's server, multiplied by the voices volume
    /// (F182), and its channel's bitrate (F26).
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
        // Voices volume (F182): multiplied here, the audio chain receives
        // per-user volumes as before. All the online users of the
        // server are set, not only those of the channel: a voice
        // that arrives before its `VoiceJoined` is already attenuated.
        let present = voice
            .and_then(|(server, channel)| Some(audible_users(states.state(server)?, channel)))
            .unwrap_or_default();
        let mut settings = self.prefs.engine_settings(address);
        settings.user_volumes =
            audible_volumes(&settings.user_volumes, &present, self.prefs.voice_volume);
        Some(AudioPlan {
            settings,
            bitrate,
            admin_mute: admin_mute(states),
            priority_right: priority_right(states),
            duck: duck(states),
            shares: self.share.heard(),
            music: self.prefs.music_volume,
            unheard: self.unheard_settings(states),
            channel: voice,
        })
    }

    /// The manager refuses to join the channel (server stopped...): the
    /// call view gives way to the chat.
    pub(crate) fn join_failed(
        &mut self,
        server: ServerId,
        error: &RequestError,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        self.voice_links.remove(&server);
        let zone = self.zone;
        self.say(|lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            VoiceText::JoinFailed(reason)
        });
        self.follow_voice(states)
    }

    /// The audio chain stopped: no one speaks any more, no level.
    pub(crate) fn audio_stopped(&mut self) {
        self.speaking = SpeakingState::Silent;
        self.level = None;
        self.mic_test_changed(crate::audio::MicTestPhase::Idle);
        self.noise_status_changed(crate::audio::NoiseStatus::AsChosen);
    }

    /// Audio chain failure (device absent, access denied...).
    pub(crate) fn audio_failed(&mut self, error: &crate::audio::AudioError) {
        self.say(|lang| VoiceText::AudioFailed(ErrorText::Audio(error).text(lang)));
    }
}

/// What the active voice's server says of my microphone; where I only listen,
/// nothing leaves it either. A reconnection
/// first gives a state where I am not in voice yet: taken for a lifted cut,
/// it would open the microphone of someone still muted (F447) and count as
/// another cut (F444).
fn admin_mute(states: &dyn ServerStates) -> Option<AdminMute> {
    let Some((server, _)) = states.active_voice() else {
        return Some(AdminMute::Free);
    };
    let state = states.state(server)?;
    if state.mic_lock(state.user_id()).is_some() {
        return Some(AdminMute::Muted);
    }
    state.self_voice(state.user_id()).map(|_| AdminMute::Free)
}

/// What keeps my microphone closed in the active voice: an admin (F108), or a
/// channel where I only listen (F605).
pub(crate) fn mic_lock(states: &dyn ServerStates) -> Option<MicLock> {
    let (server, _) = states.active_voice()?;
    let state = states.state(server)?;
    state.mic_lock(state.user_id())
}

/// Users whom the voices volume must set (F182): those online
/// on the server and those of the voice channel, even not yet announced online.
fn audible_users(state: &ServerState, channel: ChannelId) -> Vec<UserId> {
    let mut users: Vec<UserId> = state.users().iter().map(|user| user.user_id).collect();
    users.extend(state.voice_participants(channel));
    users
}
