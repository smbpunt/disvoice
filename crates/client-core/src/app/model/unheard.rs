//! "Nobody hears you" (F442 to F446): when the audio chain must watch for a
//! voice lost behind a closed microphone, and what the interface does of its
//! alert: a sound, and the microphone button that blinks for 5 seconds. All
//! of it stays on this machine: no command to a server may come out of here
//! (F447).

use std::time::{Duration, Instant};

use disvoice_protocol::{ChannelId, SpeakingState};

use super::super::command::Command;
use super::super::intent::UnheardIntent;
use super::super::states::ServerStates;
use super::settings::flip;
use super::{AppModel, mic_lock};
use crate::audio::{
    Activation, Company, CueKind, MicTestPhase, MuteState, Toggle, UnheardSettings,
};
use crate::servers::ServerId;
use crate::state::MicLock;

/// How long the button blinks (F445).
const SHOWN_FOR: Duration = Duration::from_secs(5);

/// Time the button stays lit, then unlit; the 5 seconds end on a change.
const BLINK_PHASE: Duration = Duration::from_millis(500);

/// What keeps my voice from the others, when I may not have noticed (F442).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cut {
    /// Microphone muted, by me or by an admin.
    Muted,
    /// Push-to-talk key not pressed.
    KeyUp,
}

/// Alert on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct UnheardAlert {
    /// Voice channel where nobody heard me.
    place: (ServerId, ChannelId),
    /// What closes the microphone, now.
    cut: Cut,
    since: Instant,
}

impl UnheardAlert {
    fn elapsed(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.since)
    }

    /// Is the blinking button lit at `now`? Lit first.
    fn lit(&self, now: Instant) -> bool {
        (self.elapsed(now).as_nanos() / BLINK_PHASE.as_nanos()).is_multiple_of(2)
    }

    /// Time left before the button changes, the end included.
    fn changes_in(&self, now: Instant) -> Duration {
        // The remainder is below one phase: it fits in 64 bits.
        let into = self.elapsed(now).as_nanos() % BLINK_PHASE.as_nanos();
        BLINK_PHASE - Duration::from_nanos(u64::try_from(into).unwrap_or_default())
    }
}

impl AppModel {
    /// What the audio chain must watch for; outside voice (microphone level
    /// of the settings), nobody could hear me.
    pub(super) fn unheard_settings(&self, states: &dyn ServerStates) -> UnheardSettings {
        UnheardSettings {
            alert: self.prefs.unheard.alert,
            push_to_talk: self.prefs.unheard.push_to_talk,
            company: company(states),
        }
    }

    /// The audio chain says that I speak and that nobody hears me. It may
    /// have said so just before the microphone reopened or before I left:
    /// only what still holds is shown and played. The chain has then given its
    /// alert for this cut: it does not come again (F444).
    pub(crate) fn unheard(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        #[cfg(test)]
        self.unheard_alerts
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let Some((place, cut)) = self.voice_lost(states) else {
            return Vec::new();
        };
        self.unheard = Some(UnheardAlert {
            place,
            cut,
            since: self.storage.clock.now(),
        });
        self.cue_command(CueKind::Unheard).into_iter().collect()
    }

    /// Takes the alert off the screen after 5 seconds, or as soon as its
    /// cause is gone (F445). The engine calls it after everything it
    /// handles, so that a cut lifted then made again does not bring it back.
    pub(crate) fn settle_unheard(&mut self, states: &dyn ServerStates) {
        let now = self.storage.clock.now();
        let lost = self.voice_lost(states);
        self.unheard = self.unheard.and_then(|alert| {
            let (place, cut) = lost?;
            // Unmuted, key not pressed: the microphone was restored all the
            // same, another cut begins (F444).
            let lifted = alert.cut == Cut::Muted && cut == Cut::KeyUp;
            let holds = place == alert.place && !lifted && alert.elapsed(now) < SHOWN_FOR;
            holds.then_some(UnheardAlert { cut, ..alert })
        });
    }

    /// While the alert is shown: is the microphone button lit?
    pub(crate) fn unheard_lit(&self) -> Option<bool> {
        self.unheard
            .map(|alert| alert.lit(self.storage.clock.now()))
    }

    /// While the alert is shown: when to draw the button again.
    pub(crate) fn unheard_changes_in(&self) -> Option<Duration> {
        self.unheard
            .map(|alert| alert.changes_in(self.storage.clock.now()))
    }

    /// "Closed microphone alert" boxes (F446).
    pub(super) fn unheard_intent(&mut self, intent: UnheardIntent) -> Vec<Command> {
        let prefs = &mut self.prefs.unheard;
        match intent {
            UnheardIntent::ToggleAlert => prefs.alert = flip(prefs.alert),
            UnheardIntent::TogglePushToTalk => prefs.push_to_talk = flip(prefs.push_to_talk),
        }
        vec![self.save_audio()]
    }

    /// Voice channel where a voice would be lost right now without my having
    /// chosen it knowingly, and why (F442); `None` if I am heard, alone, out
    /// of voice, deafened or testing my microphone, or if I do not want to
    /// know. Nor where I only listen (F605): no gesture of mine would make me
    /// heard.
    fn voice_lost(&self, states: &dyn ServerStates) -> Option<((ServerId, ChannelId), Cut)> {
        let place = states.active_voice()?;
        let watched =
            self.prefs.unheard.alert == Toggle::On && company(states) == Company::Accompanied;
        if !watched || self.mic_test != MicTestPhase::Idle {
            return None;
        }
        let cut = match (mic_lock(states), self.prefs.audio.mute) {
            (Some(MicLock::ListenOnly), _) | (_, MuteState::Deafened) => None,
            (Some(MicLock::Admin), MuteState::MicMuted | MuteState::Open)
            | (None, MuteState::MicMuted) => Some(Cut::Muted),
            (None, MuteState::Open) => self.key_up().then_some(Cut::KeyUp),
        };
        cut.map(|cut| (place, cut))
    }

    /// Does push-to-talk keep the microphone closed, in a case to alert
    /// about? A key that opens it makes me "speaking" for as long as it is
    /// open.
    fn key_up(&self) -> bool {
        self.prefs.audio.activation == Activation::PushToTalk
            && self.prefs.unheard.push_to_talk == Toggle::On
            && self.speaking == SpeakingState::Silent
    }
}

/// Is anyone else, a bot included, in my voice channel?
fn company(states: &dyn ServerStates) -> Company {
    let others = states
        .active_voice()
        .and_then(|(server, channel)| Some((states.state(server)?, channel)))
        .is_some_and(|(state, channel)| {
            let me = state.user_id();
            state
                .voice_participants(channel)
                .into_iter()
                .any(|user| user != me)
        });
    if others {
        Company::Accompanied
    } else {
        Company::Alone
    }
}
