//! Confirmation of destructive actions (F94): deletion through
//! `apply_config`, kick, ban. The bot gives a code, an admin replies
//! "confirmer CODE" in the channel, and this module checks the code and its
//! expiry, never the LLM. Pure logic: randomness and time are passed as
//! parameters.

use std::time::{Duration, Instant};

use disvoice_client_core::admin_tools::ToolCall;
use disvoice_protocol::{BanDuration, ConfigRevision, ConfigText, DeletionPolicy, UserId};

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
    /// Kick.
    Kick(UserId),
    /// Ban.
    Ban(UserId, BanDuration),
}

/// Does the call need a confirmation? The other tools destroy nothing:
/// without `allow_deletions`, the server refuses any deletion.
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
        ToolCall::Kick { user_id } => Some(Destructive::Kick(*user_id)),
        ToolCall::Ban { user_id, duration } => Some(Destructive::Ban(*user_id, *duration)),
        ToolCall::ReadConfig
        | ToolCall::PlanConfig { .. }
        | ToolCall::ListUsers
        | ToolCall::Unban { .. } => None,
    }
}

/// An admin's reply, as seen by the bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Not a confirmation: ordinary message.
    NotACommand,
    /// Valid code: the call to execute.
    Confirmed(ToolCall),
    /// No pending code with that name.
    Unknown,
    /// Expired code: nothing is done.
    Expired,
}

#[derive(Debug)]
struct Pending {
    code: ConfirmationCode,
    call: ToolCall,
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

    /// Puts `call` on hold under `code`, valid from `now`.
    pub fn propose(&mut self, code: ConfirmationCode, call: ToolCall, now: Instant) {
        self.pending.retain(|pending| {
            pending.code != code && now.saturating_duration_since(pending.expires) < EXPIRED_MEMORY
        });
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push(Pending {
            code,
            call,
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
            Answer::Confirmed(pending.call)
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
mod tests {
    use disvoice_protocol::Id;

    use super::*;

    fn kick() -> ToolCall {
        ToolCall::Kick {
            user_id: Id::new(4).unwrap(),
        }
    }

    fn confirmations() -> Confirmations {
        Confirmations::new(ConfirmationDelay::new(Duration::from_secs(300)).unwrap())
    }

    #[test]
    fn codes_use_the_readable_alphabet() {
        let code = ConfirmationCode::from_random([0, 31, 32, 255, 7, 100]);
        assert_eq!(code.as_str().len(), CODE_LENGTH);
        assert!(
            code.as_str()
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
        );
        assert!(!code.as_str().contains(['0', 'O', '1', 'I', 'L']));
    }

    #[test]
    fn only_destructive_calls_need_a_confirmation() {
        assert_eq!(
            destructive(&kick()),
            Some(Destructive::Kick(Id::new(4).unwrap()))
        );
        assert_eq!(destructive(&ToolCall::ReadConfig), None);
        assert_eq!(destructive(&ToolCall::ListUsers), None);
    }

    #[test]
    fn right_code_in_time_confirms_once() {
        let now = Instant::now();
        let mut confirmations = confirmations();
        let code = ConfirmationCode::from_random([1, 2, 3, 4, 5, 6]);
        confirmations.propose(code.clone(), kick(), now);
        assert_eq!(confirmations.answer("bonjour", now), Answer::NotACommand);
        assert_eq!(
            confirmations.answer("confirmer ZZZZZZ", now),
            Answer::Unknown
        );
        let answer = format!("  Confirmer {} ", code.as_str().to_lowercase());
        assert_eq!(
            confirmations.answer(&answer, now + Duration::from_secs(10)),
            Answer::Confirmed(kick())
        );
        let again = format!("confirmer {}", code.as_str());
        assert_eq!(
            confirmations.answer(&again, now),
            Answer::Unknown,
            "single use"
        );
    }

    #[test]
    fn expired_code_does_nothing() {
        let now = Instant::now();
        let mut confirmations = confirmations();
        let code = ConfirmationCode::from_random([9; 6]);
        confirmations.propose(code.clone(), kick(), now);
        let answer = format!("confirmer {}", code.as_str());
        assert_eq!(
            confirmations.answer(&answer, now + Duration::from_secs(300)),
            Answer::Expired
        );
    }

    #[test]
    fn pending_actions_are_bounded() {
        let now = Instant::now();
        let mut confirmations = confirmations();
        for n in 0..=MAX_PENDING as u8 {
            confirmations.propose(ConfirmationCode::from_random([n; 6]), kick(), now);
        }
        let first = ConfirmationCode::from_random([0; 6]);
        let answer = format!("confirmer {}", first.as_str());
        assert_eq!(confirmations.answer(&answer, now), Answer::Unknown);
    }
}
