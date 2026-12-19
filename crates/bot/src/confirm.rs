//! Confirmation of destructive actions (F94): deletion through
//! `apply_config`, cleanup (F262), kick, ban. The bot gives a code, an admin replies
//! "confirmer CODE" in the channel, and this module checks the code and its
//! expiry, never the LLM. Pure logic: randomness and time are passed as
//! parameters.

use std::time::{Duration, Instant};

use disvoice_client_core::admin_tools::ToolCall;
use disvoice_protocol::{
    BanDuration, CleanupAction, CleanupCount, ConfigRevision, ConfigText, DeletionPolicy, UserId,
};

use crate::config::ConfirmationDelay;

/// Word that introduces a confirmation.
pub const COMMAND: &str = "confirmer";

/// Code characters: no 0/O nor 1/I/L, easy to copy.
const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// Length of a code.
pub const CODE_LENGTH: usize = 6;

/// Maximum pending actions; beyond that, the oldest is forgotten.
const MAX_PENDING: usize = 8;

/// How long an expired code is still recognised as such.
const EXPIRED_MEMORY: Duration = Duration::from_secs(3600);

/// Confirmation code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmationCode(String);

impl ConfirmationCode {
    /// Code drawn from six random bytes.
    pub fn from_random(bytes: [u8; CODE_LENGTH]) -> Self {
        let code = bytes
            .into_iter()
            .map(|byte| char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]))
            .collect();
        Self(code)
    }

    /// Text of the code.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Destructive action requested by the LLM, before confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destructive {
    /// `apply_config` with `allow_deletions`: its plan, computed by the
    /// server, is shown beforehand.
    Deletions {
        /// Wanted configuration.
        toml: ConfigText,
        /// Revision read.
        base_revision: ConfigRevision,
    },
    /// `apply_cleanup` with `allow_deletions`: what it would remove,
    /// computed by the server, is shown beforehand.
    Cleanup(CleanupAction),
    /// Kick.
    Kick(UserId),
    /// Ban.
    Ban(UserId, BanDuration),
}

/// Does the call need a confirmation? The other tools destroy nothing:
/// without `allow_deletions`, the server refuses any deletion or cleanup.
pub fn destructive(call: &ToolCall) -> Option<Destructive> {
    match call {
        ToolCall::ApplyConfig {
            toml,
            base_revision,
            deletions,
        } => match deletions {
            DeletionPolicy::Allow => Some(Destructive::Deletions {
                toml: toml.clone(),
                base_revision: *base_revision,
            }),
            DeletionPolicy::Refuse => None,
        },
        ToolCall::ApplyCleanup { target, deletions } => match deletions {
            DeletionPolicy::Allow => Some(Destructive::Cleanup(*target)),
            DeletionPolicy::Refuse => None,
        },
        ToolCall::Kick { user_id } => Some(Destructive::Kick(*user_id)),
        ToolCall::Ban { user_id, duration } => Some(Destructive::Ban(*user_id, *duration)),
        ToolCall::ReadConfig
        | ToolCall::PlanConfig { .. }
        | ToolCall::ListUsers
        | ToolCall::Unban { .. }
        | ToolCall::ReadStorage
        | ToolCall::PlanCleanup { .. } => None,
    }
}

/// Action put on hold until an admin confirms it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proposal {
    /// A cleanup and what its plan said would leave: planned again at the
    /// confirmation, done only if that count did not change.
    Cleanup {
        /// Cleanup.
        target: CleanupAction,
        /// Count shown with the code.
        planned: CleanupCount,
    },
    /// Any other action, executed as it is.
    Call(ToolCall),
}

impl Proposal {
    /// A cleanup put on hold. Emptying a channel removes whatever it holds
    /// at the confirmation: messages written after the plan (in the bot's
    /// own channel, the code and its confirmation) do not make it stale,
    /// and the result tells what really left. A file cleanup, or a purge
    /// of the direct messages, is done only if its count did not change.
    pub fn cleanup(target: CleanupAction, planned: CleanupCount) -> Self {
        match target {
            CleanupAction::ChannelMessages { .. } => Proposal::Call(ToolCall::ApplyCleanup {
                target,
                deletions: DeletionPolicy::Allow,
            }),
            CleanupAction::ChannelFiles { .. }
            | CleanupAction::FilesOlderThan { .. }
            | CleanupAction::File { .. }
            | CleanupAction::DirectMessagesOlderThan { .. } => {
                Proposal::Cleanup { target, planned }
            }
        }
    }
}

/// A file cleanup planned again at its confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recheck {
    /// Same count: it is done.
    Unchanged,
    /// Another count: nothing is done, a new code is given.
    Changed,
    /// Nothing would leave any more: nothing is done, no new code.
    NothingLeft,
}

/// Compares what the plan said with what the server says now.
pub fn recheck(planned: CleanupCount, current: CleanupCount) -> Recheck {
    if current == planned {
        Recheck::Unchanged
    } else if current == CleanupCount::default() {
        Recheck::NothingLeft
    } else {
        Recheck::Changed
    }
}

/// An admin's reply, as seen by the bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Not a confirmation: ordinary message.
    NotACommand,
    /// Valid code: the action to execute.
    Confirmed(Proposal),
    /// No pending code with that name.
    Unknown,
    /// Expired code: nothing is done.
    Expired,
}

#[derive(Debug)]
struct Pending {
    code: ConfirmationCode,
    proposal: Proposal,
    expires: Instant,
}

/// Actions awaiting confirmation.
#[derive(Debug)]
pub struct Confirmations {
    delay: ConfirmationDelay,
    pending: Vec<Pending>,
}

impl Confirmations {
    /// No pending action.
    pub fn new(delay: ConfirmationDelay) -> Self {
        Self {
            delay,
            pending: Vec::new(),
        }
    }

    /// Validity of a code.
    pub fn delay(&self) -> Duration {
        self.delay.get()
    }

    /// Puts `proposal` on hold under `code`, valid from `now`.
    pub fn propose(&mut self, code: ConfirmationCode, proposal: Proposal, now: Instant) {
        self.pending.retain(|pending| {
            pending.code != code && now.saturating_duration_since(pending.expires) < EXPIRED_MEMORY
        });
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push(Pending {
            code,
            proposal,
            expires: now + self.delay.get(),
        });
    }

    /// Reads an admin message: a confirmation consumes its code, whether
    /// valid or expired.
    pub fn answer(&mut self, text: &str, now: Instant) -> Answer {
        let Some(code) = parse_command(text) else {
            return Answer::NotACommand;
        };
        let Some(index) = self
            .pending
            .iter()
            .position(|pending| pending.code.as_str() == code)
        else {
            return Answer::Unknown;
        };
        let pending = self.pending.remove(index);
        if now >= pending.expires {
            Answer::Expired
        } else {
            Answer::Confirmed(pending.proposal)
        }
    }
}

/// Code of a "confirmer CODE" message (case-insensitive), in
/// uppercase.
fn parse_command(text: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let command = words.next()?;
    let code = words.next()?;
    if words.next().is_some() || !command.eq_ignore_ascii_case(COMMAND) {
        return None;
    }
    Some(code.to_ascii_uppercase())
}

/// Text posted in the channel to ask for confirmation.
pub fn prompt(action: &str, code: &ConfirmationCode, delay: Duration) -> String {
    let minutes = delay.as_secs().div_ceil(60);
    format!(
        "Action à confirmer : {action}\nPour l'exécuter, un admin répond dans ce canal : \
         {COMMAND} {} (valable {minutes} min). Sans confirmation, rien n'est fait.",
        code.as_str()
    )
}

#[cfg(test)]
mod tests;
