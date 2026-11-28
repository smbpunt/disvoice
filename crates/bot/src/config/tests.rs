//! Lecture et validation de la configuration du bot, clé API masquée.

use super::*;

const MINIMAL: &str = "[server]\naddress = \"vocal.example.org:7443\"\nchannel_id = 3\n\
                       [llm]\nprovider = \"anthropic\"\nmodel = \"claude-opus-5-5\"\n";

#[test]
fn minimal_file_takes_the_defaults() {
    let config = BotConfig::parse(MINIMAL).unwrap();
    assert_eq!(config.nickname.as_str(), DEFAULT_NICKNAME);
    assert_eq!(config.channel.get(), 3);
    assert_eq!(config.llm.url, "https://api.anthropic.com");
    assert_eq!(config.llm.max_tokens, 16_000);
    assert_eq!(config.limits.requests_per_minute.get(), 10);
    assert_eq!(config.limits.context.messages(), 40);
    assert_eq!(config.limits.confirmation.get(), Duration::from_secs(300));
}

/// Le fichier d'exemple livré se lit tel quel.
#[test]
fn example_file_is_valid() {
    let config = BotConfig::parse(include_str!("../../disvoice-bot.example.toml")).unwrap();
    assert_eq!(config.llm.provider, ProviderKind::Anthropic);
    assert_eq!(config.llm.model, "claude-opus-5-5");
}

#[test]
fn openai_compatible_with_its_own_url() {
    let text = "[server]\naddress = \"127.0.0.1:7443\"\nnickname = \"robot\"\nchannel_id = 1\n\
                [llm]\nprovider = \"openai\"\nurl = \"http://localhost:11434/v1/\"\n\
                model = \"llama3\"\n[limits]\nrequests_per_minute = 3\n";
    let config = BotConfig::parse(text).unwrap();
    assert_eq!(config.llm.provider, ProviderKind::OpenAi);
    assert_eq!(config.llm.url, "http://localhost:11434/v1");
    assert_eq!(config.limits.requests_per_minute.get(), 3);
    assert_eq!(config.limits.context.chars(), 24_000, "défaut gardé");
}

#[test]
fn bad_values_are_refused_with_their_field() {
    let field = |text: &str| match BotConfig::parse(text) {
        Err(ConfigError::Invalid { field, .. }) => field,
        other => panic!("refus attendu : {other:?}"),
    };
    let with = |extra: &str| format!("{MINIMAL}{extra}");
    assert_eq!(
        field(&with("[limits]\nrequests_per_minute = 0\n")),
        "limits.requests_per_minute"
    );
    assert_eq!(
        field(&with("[limits]\ncontext_chars = 100\n")),
        "limits.context_chars"
    );
    assert_eq!(
        field(&MINIMAL.replace("channel_id = 3", "channel_id = 0")),
        "server.channel_id"
    );
    let ftp = MINIMAL.replace("model =", "url = \"ftp://x\"\nmodel =");
    assert_eq!(field(&ftp), "llm.url");
    assert!(matches!(
        BotConfig::parse(&with("api_key = \"x\"\n")),
        Err(ConfigError::Syntax(_))
    ));
}

/// F95 : la clé n'apparaît ni en `Debug` ni en `Display`.
#[test]
fn api_key_is_never_displayed() {
    let key = ApiKey::new("sk-secret-123").unwrap();
    assert_eq!(format!("{key:?}"), "ApiKey(***)");
    assert_eq!(key.to_string(), "***");
    assert_eq!(key.redact("x sk-secret-123 y"), "x *** y");
    assert!(ApiKey::new("avec espace").is_err());
    assert!(ApiKey::new("").is_err());
}
