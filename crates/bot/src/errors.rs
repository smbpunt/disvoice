//! LLM provider errors, and their explanation for the channel (F98):
//! a clear message that says what to do, never including the API key.

use crate::config::{API_KEY_VARIABLE, ApiKey};

/// Maximum length of a provider message repeated in the channel.
const PROVIDER_MESSAGE_CHARS: usize = 300;

/// Failure of a provider request.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LlmError {
    /// Key missing, invalid or without rights (401, 403).
    #[error("clé API refusée")]
    Unauthorized,
    /// Provider rate limit or quota (429).
    #[error("limite de débit ou quota du fournisseur atteint")]
    RateLimited,
    /// Provider overloaded or down (5xx, 529).
    #[error("fournisseur surchargé ou indisponible")]
    Overloaded,
    /// Request rejected for another reason.
    #[error("requête refusée par le fournisseur ({status:?}) : {message}")]
    Rejected {
        /// HTTP code, if any.
        status: Option<u16>,
        /// Provider message.
        message: String,
    },
    /// Provider unreachable.
    #[error("fournisseur injoignable : {0}")]
    Network(String),
    /// Unreadable response or interrupted stream.
    #[error("réponse illisible du fournisseur : {0}")]
    InvalidResponse(String),
}

impl LlmError {
    /// Error matching a failing HTTP code and the message read from the
    /// response body.
    pub(crate) fn from_status(status: u16, message: String) -> Self {
        match status {
            401 | 403 => LlmError::Unauthorized,
            429 => LlmError::RateLimited,
            500..=599 => LlmError::Overloaded,
            _ => LlmError::Rejected {
                status: Some(status),
                message,
            },
        }
    }

    /// Error matching an Anthropic error type, received in the
    /// stream.
    pub(crate) fn from_kind(kind: &str, message: String) -> Self {
        match kind {
            "authentication_error" | "permission_error" => LlmError::Unauthorized,
            "rate_limit_error" => LlmError::RateLimited,
            "overloaded_error" | "api_error" => LlmError::Overloaded,
            _ => LlmError::Rejected {
                status: None,
                message,
            },
        }
    }
}

/// Explanation posted in the channel; the key, if a provider
/// echoed it back, is masked.
pub fn explain(error: &LlmError, key: Option<&ApiKey>) -> String {
    let text = match error {
        LlmError::Unauthorized => format!(
            "Erreur du fournisseur LLM : clé API refusée. Vérifier la variable \
             {API_KEY_VARIABLE} du bot (clé valide, droits sur le modèle), puis relancer le bot."
        ),
        LlmError::RateLimited => "Erreur du fournisseur LLM : limite de débit ou quota atteint. \
             Réessayer dans un moment, ou vérifier le crédit du compte."
            .to_owned(),
        LlmError::Overloaded => "Erreur du fournisseur LLM : service surchargé ou indisponible. \
             Réessayer dans un moment."
            .to_owned(),
        LlmError::Rejected { status, message } => {
            let status = status.map_or(String::new(), |code| format!(" (HTTP {code})"));
            format!(
                "Erreur du fournisseur LLM{status} : requête refusée. Vérifier le modèle et \
                 l'URL de la configuration du bot. Message : {}",
                shorten(message)
            )
        }
        LlmError::Network(detail) => format!(
            "Erreur : fournisseur LLM injoignable ({}). Vérifier l'URL de la configuration \
             du bot et l'accès réseau.",
            shorten(detail)
        ),
        LlmError::InvalidResponse(detail) => format!(
            "Erreur : réponse illisible du fournisseur LLM ({}).",
            shorten(detail)
        ),
    };
    match key {
        Some(key) => key.redact(&text),
        None => text,
    }
}

fn shorten(text: &str) -> String {
    let mut short: String = text.chars().take(PROVIDER_MESSAGE_CHARS).collect();
    if text.chars().count() > PROVIDER_MESSAGE_CHARS {
        short.push('…');
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statuses_become_clear_errors() {
        assert_eq!(
            LlmError::from_status(401, String::new()),
            LlmError::Unauthorized
        );
        assert_eq!(
            LlmError::from_status(429, String::new()),
            LlmError::RateLimited
        );
        assert_eq!(
            LlmError::from_status(529, String::new()),
            LlmError::Overloaded
        );
        assert!(matches!(
            LlmError::from_status(404, "model".into()),
            LlmError::Rejected {
                status: Some(404),
                ..
            }
        ));
        assert_eq!(
            LlmError::from_kind("overloaded_error", String::new()),
            LlmError::Overloaded
        );
    }

    #[test]
    fn explanations_say_what_to_do_without_the_key() {
        let key = ApiKey::new("sk-very-secret").unwrap();
        let text = explain(&LlmError::Unauthorized, Some(&key));
        assert!(text.contains(API_KEY_VARIABLE), "{text}");
        let echoed = LlmError::Rejected {
            status: Some(400),
            message: "bad key sk-very-secret".into(),
        };
        let text = explain(&echoed, Some(&key));
        assert!(!text.contains("sk-very-secret"), "{text}");
        assert!(text.contains("HTTP 400"));
        let long = LlmError::Network("x".repeat(1000));
        assert!(explain(&long, None).chars().count() < 600);
    }
}
