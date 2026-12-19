//! Server states of the tests, kept as the manager keeps them.

use std::collections::{HashMap, HashSet};

use disvoice_protocol::ChannelId;

use crate::address::ServerAddress;
use crate::app::command::Command;
use crate::app::states::ServerStates;
use crate::fingerprint::Fingerprint;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Server states and active voice channel, kept as the
/// manager keeps them.
#[derive(Default)]
pub(crate) struct TestStates {
    pub(super) servers: HashMap<ServerId, ServerState>,
    pub(super) voice: Option<(ServerId, ChannelId)>,
    /// Fingerprints saved, by address.
    pub(super) pins: HashMap<ServerAddress, Fingerprint>,
    /// Servers whose file session is open: connected, as the manager
    /// says it after `Status(Connected)`.
    pub(super) open: HashSet<ServerId>,
}

impl ServerStates for TestStates {
    fn state(&self, server: ServerId) -> Option<&ServerState> {
        self.servers.get(&server)
    }

    fn active_voice(&self) -> Option<(ServerId, ChannelId)> {
        self.voice
    }

    fn pinned(&self, address: &ServerAddress) -> Option<Fingerprint> {
        self.pins.get(address).copied()
    }

    fn files_open(&self, server: ServerId) -> bool {
        self.open.contains(&server)
    }
}

impl TestStates {
    /// Local effects of the engine: marking as read and the requested
    /// history page touch the state right away, the active voice channel
    /// follows the model's orders (F07), a choice the server acknowledged
    /// enters the state (F335, F339).
    pub(super) fn apply_local(&mut self, commands: &[Command]) {
        for command in commands {
            match command {
                Command::FetchHistory {
                    server,
                    channel,
                    anchor,
                } => {
                    if let Some(state) = self.servers.get_mut(server) {
                        state.history_requested(*channel, *anchor);
                    }
                }
                Command::MarkRead {
                    server,
                    channel,
                    message,
                } => {
                    if let Some(state) = self.servers.get_mut(server) {
                        state.mark_read(*channel, *message);
                    }
                }
                Command::Chosen { server, choice } => {
                    if let Some(state) = self.servers.get_mut(server) {
                        state.chosen(*choice);
                    }
                }
                Command::JoinVoice { server, channel } => {
                    self.voice = Some((*server, *channel));
                }
                Command::LeaveVoice => self.voice = None,
                _ => {}
            }
        }
    }
}
