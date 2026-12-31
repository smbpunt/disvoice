//! Priority speaker (F429 to F441): who may use the key, what the voice's
//! server is told of it, and whom a priority speaker lowers here. The key
//! itself is judged by the microphone gate alone; who speaks with priority, me
//! included, is known only from the server's events
//! ([`crate::state::ServerState::is_priority_speaker`]).

use std::collections::BTreeSet;

use disvoice_protocol::{ClientMessage, PriorityRequest, PriorityState, UserId};

use super::super::command::{Command, Purpose};
use super::super::states::ServerStates;
use super::AppModel;
use crate::audio::{Duck, PriorityRight, PriorityVoice};
use crate::servers::ServerId;
use crate::state::rights::ServerRight;

impl AppModel {
    /// May I speak with priority on a server this client has been connected to
    /// since its launch (F432)?
    pub(crate) fn priority_somewhere(&self, states: &dyn ServerStates) -> bool {
        self.slots
            .iter()
            .any(|slot| may_have_priority(slot.id, states))
    }

    /// The priority speaker key has opened the microphone, or no longer
    /// holds it open: the voice's server starts or ends my priority. The end
    /// goes only to the server that was asked for the start; one where I have
    /// no right to it any more has already ended it (F441).
    pub(crate) fn priority_voice_changed(
        &mut self,
        voice: PriorityVoice,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let asked = self.priority_asked.take();
        let Some(server) = priority_in_voice(states) else {
            return Vec::new();
        };
        let state = match voice {
            PriorityVoice::On { .. } => {
                self.priority_asked = Some(server);
                PriorityState::Priority
            }
            PriorityVoice::Off if asked == Some(server) => PriorityState::Normal,
            PriorityVoice::Off => return Vec::new(),
        };
        vec![Command::Request {
            server,
            message: ClientMessage::Priority(PriorityRequest::SetPrioritySpeaker { state }),
            purpose: Purpose::PrioritySpeaker,
        }]
    }
}

/// May the key open the microphone: do I have this right on the active
/// voice's server (F431)?
pub(super) fn priority_right(states: &dyn ServerStates) -> PriorityRight {
    match priority_in_voice(states) {
        Some(_) => PriorityRight::Granted,
        None => PriorityRight::Denied,
    }
}

/// Whom to lower in the active voice (F433, F434): only what its server says
/// counts, neither the key nor what I asked for (F441).
pub(super) fn duck(states: &dyn ServerStates) -> Duck {
    let Some(state) = states
        .active_voice()
        .and_then(|(server, _)| states.state(server))
    else {
        return Duck::Off;
    };
    let except: BTreeSet<UserId> = state.priority_speakers().collect();
    if except.is_empty() || except.contains(&state.user_id()) {
        return Duck::Off;
    }
    Duck::Others {
        attenuation: state.priority_attenuation(),
        except,
    }
}

/// Server of the active voice, if I may speak with priority there.
fn priority_in_voice(states: &dyn ServerStates) -> Option<ServerId> {
    let (server, _) = states.active_voice()?;
    may_have_priority(server, states).then_some(server)
}

fn may_have_priority(server: ServerId, states: &dyn ServerStates) -> bool {
    states
        .state(server)
        .is_some_and(|state| state.may(ServerRight::ModerateVoice))
}
