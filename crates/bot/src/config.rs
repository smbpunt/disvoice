//! Configuration du bot : son propre fichier TOML (serveur, pseudo, canal,
//! fournisseur, URL, modèle, limites), validé à la lecture. La clé API n'y
//! est jamais : elle vient de `DISVOICE_BOT_API_KEY` ([`ApiKey`]).

use std::fmt;
use std::time::Duration;

use disvoice_client_core::ServerAddress;
use disvoice_protocol::{ChannelId, Id, Nickname};
use serde::Deserialize;

/// Variable d'environnement de la clé API du fournisseur.
pub const API_KEY_VARIABLE: &str = "DISVOICE_BOT_API_KEY";

/// Pseudo par défaut du bot.
pub const DEFAULT_NICKNAME: &str = "disvoice-bot";

/// Configuration invalide.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConfigError {
    /// TOML illisible ou champ inconnu.
    #[error("configuration du bot illisible : {0}")]
    Syntax(String),
    /// Valeur hors bornes ou mal formée.
    #[error("{field} invalide : {reason}")]
    Invalid {
        /// Champ en cause.
        field: &'static str,
        /// Ce qui ne va pas.
        reason: String,
    },
}

fn invalid(field: &'static str, reason: impl fmt::Display) -> ConfigError {
    ConfigError::Invalid {
        field,
        reason: reason.to_string(),
    }
}

/// Clé API : jamais affichée, ni par `Debug`, ni par `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct ApiKey(String);

impl ApiKey {
    /// Valide une clé : non vide, caractères visibles seulement (elle part
    /// dans un en-tête HTTP).
    pub fn new(key: impl Into<String>) -> Result<Self, ConfigError> {
        let key = key.into();
        let visible = |c: char| c.is_ascii_graphic();
        if key.is_empty() || !key.chars().all(visible) {
            return Err(invalid(
                API_KEY_VARIABLE,
                "vide ou avec des caractères non imprimables",
            ));
        }
        Ok(Self(key))
    }

    /// Clé lue dans [`API_KEY_VARIABLE`] ; `None` si elle est absente ou
    /// vide (modèle local sans clé).
    pub fn from_env() -> Result<Option<Self>, ConfigError> {
        match std::env::var(API_KEY_VARIABLE) {
            Ok(key) if key.is_empty() => Ok(None),
            Ok(key) => Self::new(key).map(Some),
            Err(std::env::VarError::NotPresent) => Ok(None),
            Err(std::env::VarError::NotUnicode(_)) => {
                Err(invalid(API_KEY_VARIABLE, "pas de l'UTF-8"))
            }
        }
    }

    /// Valeur de la clé, pour l'en-tête d'authentification seulement.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }

    /// Remplace toute occurrence de la clé dans `text`.
    pub(crate) fn redact(&self, text: &str) -> String {
        text.replace(&self.0, "***")
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(***)")
    }
}

impl fmt::Display for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("***")
    }
}

/// Fournisseur LLM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum ProviderKind {
    /// API Messages d'Anthropic.
    #[serde(rename = "anthropic")]
    Anthropic,
    /// API compatible Chat Completions d'OpenAI (OpenAI, Mistral, Ollama…).
    #[serde(rename = "openai")]
    OpenAi,
}

impl ProviderKind {
    /// URL de base par défaut.
    pub fn default_url(self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "https://api.anthropic.com",
            ProviderKind::OpenAi => "https://api.openai.com/v1",
        }
    }
}

/// Requêtes au fournisseur par minute, de 1 à 600.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RequestsPerMinute(u32);

impl RequestsPerMinute {
    /// Valide la limite.
    pub fn new(value: u32) -> Result<Self, ConfigError> {
        bounded("limits.requests_per_minute", value, 1, 600).map(Self)
    }

    /// Valeur.
    pub fn get(self) -> u32 {
        self.0
    }
}

/// Taille maximale du contexte : derniers messages du canal (1 à 200) et
/// caractères (2 000 à 200 000, au moins un message entier).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContextLimits {
    messages: usize,
    chars: usize,
}

impl ContextLimits {
    /// Valide les deux bornes.
    pub fn new(messages: u32, chars: u32) -> Result<Self, ConfigError> {
        let messages = bounded("limits.context_messages", messages, 1, 200)?;
        let chars = bounded("limits.context_chars", chars, 2_000, 200_000)?;
        Ok(Self {
            messages: messages as usize,
            chars: chars as usize,
        })
    }

    /// Nombre maximal de messages.
    pub fn messages(self) -> usize {
        self.messages
    }

    /// Nombre maximal de caractères.
    pub fn chars(self) -> usize {
        self.chars
    }
}

/// Validité d'un code de confirmation, d'une seconde à une heure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfirmationDelay(Duration);

impl ConfirmationDelay {
    /// Valide la durée.
    pub fn new(delay: Duration) -> Result<Self, ConfigError> {
        if delay < Duration::from_secs(1) || delay > Duration::from_secs(3600) {
            return Err(invalid(
                "limits.confirmation_minutes",
                "entre 1 et 60 minutes",
            ));
        }
        Ok(Self(delay))
    }

    /// Durée.
    pub fn get(self) -> Duration {
        self.0
    }
}

/// Garde-fous (F96, F98) et validité des codes de confirmation (F94).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Requêtes au fournisseur par minute.
    pub requests_per_minute: RequestsPerMinute,
    /// Taille maximale du contexte.
    pub context: ContextLimits,
    /// Validité d'un code de confirmation.
    pub confirmation: ConfirmationDelay,
}

/// Fournisseur, URL, modèle (F95).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmConfig {
    /// Fournisseur.
    pub provider: ProviderKind,
    /// URL de base, sans `/` final.
    pub url: String,
    /// Modèle.
    pub model: String,
    /// Jetons de sortie au plus par réponse.
    pub max_tokens: u32,
}

/// Configuration complète du bot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotConfig {
    /// Serveur Disvoice.
    pub address: ServerAddress,
    /// Pseudo du bot.
    pub nickname: Nickname,
    /// Seul canal lu (F92).
    pub channel: ChannelId,
    /// Fournisseur LLM.
    pub llm: LlmConfig,
    /// Garde-fous.
    pub limits: Limits,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    server: RawServer,
    llm: RawLlm,
    #[serde(default)]
    limits: RawLimits,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawServer {
    address: String,
    #[serde(default)]
    nickname: Option<String>,
    channel_id: u64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLlm {
    provider: ProviderKind,
    #[serde(default)]
    url: Option<String>,
    model: String,
    #[serde(default = "default_max_tokens")]
    max_tokens: u32,
}

fn default_max_tokens() -> u32 {
    16_000
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct RawLimits {
    requests_per_minute: u32,
    context_messages: u32,
    context_chars: u32,
    confirmation_minutes: u32,
}

impl Default for RawLimits {
    fn default() -> Self {
        Self {
            requests_per_minute: 10,
            context_messages: 40,
            context_chars: 24_000,
            confirmation_minutes: 5,
        }
    }
}

impl BotConfig {
    /// Lit et valide le TOML de configuration du bot.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        let raw: RawConfig =
            toml::from_str(text).map_err(|error| ConfigError::Syntax(error.to_string()))?;
        let address = raw
            .server
            .address
            .parse()
            .map_err(|error| invalid("server.address", error))?;
        let nickname = raw.server.nickname.as_deref().unwrap_or(DEFAULT_NICKNAME);
        let nickname =
            Nickname::new(nickname).map_err(|error| invalid("server.nickname", error))?;
        let channel =
            Id::new(raw.server.channel_id).map_err(|error| invalid("server.channel_id", error))?;
        Ok(Self {
            address,
            nickname,
            channel,
            llm: llm(raw.llm)?,
            limits: limits(&raw.limits)?,
        })
    }
}

fn llm(raw: RawLlm) -> Result<LlmConfig, ConfigError> {
    let url = raw
        .url
        .unwrap_or_else(|| raw.provider.default_url().to_owned());
    let parsed = reqwest::Url::parse(&url).map_err(|error| invalid("llm.url", error))?;
    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(invalid(
                "llm.url",
                format!("schéma {other} : http ou https"),
            ));
        }
    }
    let model = raw.model.trim();
    if model.is_empty() || model.chars().any(char::is_control) {
        return Err(invalid("llm.model", "vide ou mal formé"));
    }
    Ok(LlmConfig {
        provider: raw.provider,
        url: url.trim_end_matches('/').to_owned(),
        model: model.to_owned(),
        max_tokens: bounded("llm.max_tokens", raw.max_tokens, 256, 128_000)?,
    })
}

fn limits(raw: &RawLimits) -> Result<Limits, ConfigError> {
    let minutes = bounded(
        "limits.confirmation_minutes",
        raw.confirmation_minutes,
        1,
        60,
    )?;
    Ok(Limits {
        requests_per_minute: RequestsPerMinute::new(raw.requests_per_minute)?,
        context: ContextLimits::new(raw.context_messages, raw.context_chars)?,
        confirmation: ConfirmationDelay::new(Duration::from_secs(u64::from(minutes) * 60))?,
    })
}

fn bounded(field: &'static str, value: u32, min: u32, max: u32) -> Result<u32, ConfigError> {
    if (min..=max).contains(&value) {
        Ok(value)
    } else {
        Err(invalid(field, format!("{value}, attendu de {min} à {max}")))
    }
}

#[cfg(test)]
mod tests;
