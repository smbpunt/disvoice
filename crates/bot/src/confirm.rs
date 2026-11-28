//! Confirmation des actions destructives (F94) : suppression par
//! `apply_config`, expulsion, bannissement. Le bot donne un code, un admin
//! répond « confirmer CODE » dans le canal, et c'est ce module qui vérifie
//! le code et son expiration, jamais le LLM. Logique pure : le hasard et
//! l'heure sont passés en paramètre.

use std::time::{Duration, Instant};

use disvoice_client_core::admin_tools::ToolCall;
use disvoice_protocol::{BanDuration, ConfigRevision, ConfigText, DeletionPolicy, UserId};

use crate::config::ConfirmationDelay;

/// Mot qui introduit une confirmation.
pub const COMMAND: &str = "confirmer";

/// Caractères des codes : sans 0/O ni 1/I/L, faciles à recopier.
const ALPHABET: &[u8; 31] = b"ABCDEFGHJKMNPQRSTUVWXYZ23456789";

/// Longueur d'un code.
pub const CODE_LENGTH: usize = 6;

/// Actions en attente au plus ; au-delà, la plus ancienne est oubliée.
const MAX_PENDING: usize = 8;

/// Durée pendant laquelle un code expiré est encore reconnu comme tel.
const EXPIRED_MEMORY: Duration = Duration::from_secs(3600);

/// Code de confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmationCode(String);

impl ConfirmationCode {
    /// Code tiré de six octets aléatoires.
    pub fn from_random(bytes: [u8; CODE_LENGTH]) -> Self {
        let code = bytes
            .into_iter()
            .map(|byte| char::from(ALPHABET[usize::from(byte) % ALPHABET.len()]))
            .collect();
        Self(code)
    }

    /// Texte du code.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Action destructive demandée par le LLM, avant confirmation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Destructive {
    /// `apply_config` avec `allow_deletions` : son plan, calculé par le
    /// serveur, est montré avant.
    Deletions {
        /// Configuration voulue.
        toml: ConfigText,
        /// Révision lue.
        base_revision: ConfigRevision,
    },
    /// Expulsion.
    Kick(UserId),
    /// Bannissement.
    Ban(UserId, BanDuration),
}

/// L'appel demande-t-il une confirmation ? Les autres outils ne détruisent
/// rien : sans `allow_deletions`, le serveur refuse toute suppression.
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

/// Réponse d'un admin, vue par le bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// Pas une confirmation : message ordinaire.
    NotACommand,
    /// Code valide : l'appel à exécuter.
    Confirmed(ToolCall),
    /// Aucun code en attente de ce nom.
    Unknown,
    /// Code expiré : rien n'est fait.
    Expired,
}

#[derive(Debug)]
struct Pending {
    code: ConfirmationCode,
    call: ToolCall,
    expires: Instant,
}

/// Actions en attente de confirmation.
#[derive(Debug)]
pub struct Confirmations {
    delay: ConfirmationDelay,
    pending: Vec<Pending>,
}

impl Confirmations {
    /// Aucune action en attente.
    pub fn new(delay: ConfirmationDelay) -> Self {
        Self {
            delay,
            pending: Vec::new(),
        }
    }

    /// Validité d'un code.
    pub fn delay(&self) -> Duration {
        self.delay.get()
    }

    /// Met `call` en attente sous `code`, valable à partir de `now`.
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

    /// Lit un message d'admin : une confirmation consomme son code, qu'il
    /// soit valide ou expiré.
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

/// Code d'un message « confirmer CODE » (casse indifférente), en
/// majuscules.
fn parse_command(text: &str) -> Option<String> {
    let mut words = text.split_whitespace();
    let command = words.next()?;
    let code = words.next()?;
    if words.next().is_some() || !command.eq_ignore_ascii_case(COMMAND) {
        return None;
    }
    Some(code.to_ascii_uppercase())
}

/// Texte posté dans le canal pour demander la confirmation.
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
            "usage unique"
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
