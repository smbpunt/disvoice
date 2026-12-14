//! Confirmation of a destructive action, around the bot (F94, F262): what
//! the server says the action would do is posted with a code, in words
//! meant for the admins; nothing that would remove nothing gets a code; at
//! the confirmation, a file cleanup is planned again and done only if its
//! count did not change (rule in [`Proposal::cleanup`]).

use std::time::Instant;

use disvoice_client_core::admin_tools::{
    CleanupPreview, ConfigPreview, Refusal, ToolCall, ToolReply, count_text, quoted,
};
use disvoice_protocol::{BanDuration, CleanupAction, CleanupCount, DeletionPolicy, UserId};

use crate::confirm::{self, ConfirmationCode, Destructive, Proposal, Recheck};
use crate::llm::LlmProvider;
use crate::run::Bot;

/// Tool result while an action waits for its confirmation.
const WAITING: &str = "Action NON exécutée : elle attend la confirmation d'un admin. Le bot a \
    affiché le plan et un code de confirmation dans le canal ; l'admin doit répondre avec ce \
    code. Ne pas rappeler l'outil.";

/// Outcome of a destructive call: the tool result for the LLM, and the
/// text to post to the admins, if any.
pub(crate) struct Proposed {
    pub(crate) reply: ToolReply,
    pub(crate) prompt: Option<String>,
}

/// The action described for the admins.
enum Described {
    /// Something would change: shown with a code.
    Ready(String, Proposal),
    /// Nothing would change or leave: no code.
    Nothing(String),
    /// The server refused the plan.
    Refused(ToolReply),
}

impl<P: LlmProvider> Bot<P> {
    /// Puts the call on hold behind a code, unless it would do nothing;
    /// the LLM only learns that the action waits for an admin.
    pub(crate) async fn propose(&mut self, call: ToolCall, action: Destructive) -> Proposed {
        let (description, proposal) = match self.describe(call, action).await {
            Described::Ready(description, proposal) => (description, proposal),
            Described::Nothing(text) => {
                let reply = format!(
                    "Action NON exécutée et sans objet : {text} Aucun code de confirmation n'a \
                     été demandé."
                );
                return Proposed {
                    reply: ToolReply::Done(reply),
                    prompt: None,
                };
            }
            Described::Refused(reply) => {
                return Proposed {
                    reply,
                    prompt: None,
                };
            }
        };
        match self.hold(&description, proposal) {
            Some(prompt) => Proposed {
                reply: ToolReply::Done(WAITING.to_owned()),
                prompt: Some(prompt),
            },
            None => Proposed {
                reply: ToolReply::Refused("tirage du code de confirmation impossible".to_owned()),
                prompt: None,
            },
        }
    }

    /// An admin confirmed: a file cleanup is planned again first. The
    /// result, or the refusal, is told to the admins.
    pub(crate) async fn on_confirmed(&mut self, proposal: Proposal) {
        let call = match proposal {
            Proposal::Call(call) => call,
            Proposal::Cleanup { target, planned } => match self.recheck(target, planned).await {
                Some(call) => call,
                None => return,
            },
        };
        let text = match self.session.execute_confirmed(call).await {
            Ok(text) => format!("Confirmé et exécuté : {text}"),
            Err(refusal) => refused_text(&refusal),
        };
        self.session.post_all(&text).await;
    }

    /// The call to make if the file cleanup still removes what was shown;
    /// otherwise says what changed, with a new code when something would
    /// still leave, and does nothing.
    async fn recheck(&mut self, target: CleanupAction, planned: CleanupCount) -> Option<ToolCall> {
        let preview = match self.session.preview_cleanup(target).await {
            Ok(preview) => preview,
            Err(refusal) => {
                self.session.post_all(&refused_text(&refusal)).await;
                return None;
            }
        };
        let changed = format!(
            "Le nettoyage a changé depuis que le code a été donné (il retirait : {}). Rien n'a \
             été fait.",
            count_text(planned)
        );
        let text = match confirm::recheck(planned, preview.count) {
            Recheck::Unchanged => {
                let deletions = DeletionPolicy::Allow;
                return Some(ToolCall::ApplyCleanup { target, deletions });
            }
            Recheck::NothingLeft => format!("{changed}\n{}", preview.text),
            Recheck::Changed => {
                let description = cleanup_description(&preview);
                match self.hold(&description, Proposal::cleanup(target, preview.count)) {
                    Some(prompt) => format!("{changed}\n{prompt}"),
                    None => format!("{changed} Redemander l'action."),
                }
            }
        };
        self.session.post_all(&text).await;
        None
    }

    /// Draws a code and keeps `proposal` under it; the text to post, or
    /// `None` if no code could be drawn.
    fn hold(&mut self, description: &str, proposal: Proposal) -> Option<String> {
        let code = random_code()?;
        let prompt = confirm::prompt(description, &code, self.confirmations.delay());
        self.confirmations.propose(code, proposal, Instant::now());
        Some(prompt)
    }

    /// The action in plain words for the admins; a deletion or a cleanup
    /// shows what the server says it would remove.
    async fn describe(&mut self, call: ToolCall, action: Destructive) -> Described {
        let text = match action {
            Destructive::Deletions {
                toml,
                base_revision,
            } => match self.session.preview_config(toml, base_revision).await {
                Ok(ConfigPreview::Changes(plan)) => {
                    format!("appliquer cette configuration.\n{plan}")
                }
                Ok(ConfigPreview::Unchanged(text)) => return Described::Nothing(text),
                Err(refusal) => return Described::Refused(ToolReply::Refused(refusal.for_llm)),
            },
            Destructive::Cleanup(target) => {
                return match self.session.preview_cleanup(target).await {
                    Ok(preview) if preview.is_empty() => Described::Nothing(preview.text),
                    Ok(preview) => {
                        let description = cleanup_description(&preview);
                        Described::Ready(description, Proposal::cleanup(target, preview.count))
                    }
                    Err(refusal) => Described::Refused(ToolReply::Refused(refusal.for_llm)),
                };
            }
            Destructive::Kick(user) => format!("expulser {}.", self.user_label(user)),
            Destructive::Ban(user, BanDuration::Permanent) => {
                format!("bannir définitivement {}.", self.user_label(user))
            }
            Destructive::Ban(user, BanDuration::Temporary { seconds }) => {
                format!("bannir {} pour {} s.", self.user_label(user), seconds.get())
            }
        };
        Described::Ready(text, Proposal::Call(call))
    }

    fn user_label(&self, user: UserId) -> String {
        let nickname = self.session.state().and_then(|state| {
            state
                .users()
                .iter()
                .find(|online| online.user_id == user)
                .map(|online| quoted(online.nickname.as_str()))
        });
        match nickname {
            Some(nickname) => format!("{nickname} (utilisateur n° {user})"),
            None => format!("l'utilisateur n° {user}"),
        }
    }
}

/// A refusal after a confirmation, for the admins: no instruction meant
/// for the LLM.
fn refused_text(refusal: &Refusal) -> String {
    format!("Confirmé, mais refusé : {}", refusal.for_admins)
}

fn cleanup_description(preview: &CleanupPreview) -> String {
    format!("faire ce nettoyage.\n{}", preview.text)
}

fn random_code() -> Option<ConfirmationCode> {
    let mut bytes = [0; confirm::CODE_LENGTH];
    getrandom::fill(&mut bytes).ok()?;
    Some(ConfirmationCode::from_random(bytes))
}
