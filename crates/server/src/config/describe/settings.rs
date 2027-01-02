//! Plain-language text of the settings of the channels: what each becomes, for
//! the server, a category or a channel (F604, F611).

use disvoice_protocol::{
    ChannelAction, ChannelFormatting, ChannelType, HistoryMode, Retention, SettingKey,
};

use super::super::document::{ChannelEntry, ChannelSettings, NamedDefaults, NamedOwn, RoleNames};
use super::super::vocabulary as word;

/// Most roles of a list named in a sentence; the others are counted.
const MAX_NAMED: usize = 3;

/// « crée le canal vocal #salon dans « Jeux » », with the settings it does not
/// follow.
pub(super) fn created_channel(channel: &ChannelEntry, place: &str) -> String {
    let word = match channel.settings.channel_type {
        ChannelType::Voice => "vocal",
        ChannelType::Text => "texte",
    };
    let text = format!("crée le canal {word} #{} {place}", channel.name);
    created(text, &channel.settings.own)
}

/// `text`, then the settings of what it creates, if it has some.
pub(super) fn created(text: String, own: &NamedOwn) -> String {
    match own_delta(&NamedOwn::default(), own) {
        settings if settings.is_empty() => text,
        settings => format!("{text}, {settings}"),
    }
}

/// What changes in a channel.
pub(super) fn channel_delta(from: &ChannelSettings, to: &ChannelSettings) -> String {
    let settings = own_delta(&from.own, &to.own);
    if from.channel_type == to.channel_type {
        return settings;
    }
    let word = match to.channel_type {
        ChannelType::Voice => "devient vocal",
        ChannelType::Text => "devient texte",
    };
    [word, settings.as_str()].join(", ")
}

/// What changes in the settings of a category or of a channel.
pub(super) fn own_delta(from: &NamedOwn, to: &NamedOwn) -> String {
    delta(own_text(from), own_text(to))
}

/// What changes in the settings of the server.
pub(super) fn defaults_delta(from: &NamedDefaults, to: &NamedDefaults) -> String {
    delta(default_text(from), default_text(to))
}

/// The texts of `to` that are not those of `from`, setting by setting.
fn delta(from: impl Fn(SettingKey) -> String, to: impl Fn(SettingKey) -> String) -> String {
    let changed = SettingKey::all().filter(|key| from(*key) != to(*key));
    changed.map(&to).collect::<Vec<_>>().join(", ")
}

fn default_text(defaults: &NamedDefaults) -> impl Fn(SettingKey) -> String {
    move |key| match key {
        SettingKey::Allowed { action } => allowed_text(action, defaults.allowed.get(action)),
        SettingKey::History => history_text(defaults.history),
        SettingKey::Formatting => formatting_text(defaults.formatting),
        SettingKey::KeepFiles => kept_text("fichiers", defaults.keep_files),
        SettingKey::KeepMessages => kept_text("messages", defaults.keep_messages),
        SettingKey::Bitrate => bitrate_text(defaults.bitrate.kbps()),
    }
}

fn own_text(own: &NamedOwn) -> impl Fn(SettingKey) -> String {
    move |key| {
        let text = match key {
            SettingKey::Allowed { action } => {
                let list = own.allowed.get(action).own();
                list.map(|list| allowed_text(action, list))
            }
            SettingKey::History => own.history.own().copied().map(history_text),
            SettingKey::Formatting => own.formatting.own().copied().map(formatting_text),
            SettingKey::KeepFiles => {
                let keep = own.keep_files.own();
                keep.map(|keep| kept_text("fichiers", *keep))
            }
            SettingKey::KeepMessages => {
                let keep = own.keep_messages.own();
                keep.map(|keep| kept_text("messages", *keep))
            }
            SettingKey::Bitrate => own.bitrate.own().map(|rate| bitrate_text(rate.kbps())),
        };
        text.unwrap_or_else(|| format!("{} comme au-dessus", label(key)))
    }
}

/// « voir et rejoindre : Membre, Raid ».
fn allowed_text(action: ChannelAction, roles: &RoleNames) -> String {
    let names = roles.as_slice();
    let shown = names.iter().take(MAX_NAMED).map(|name| name.as_str());
    let shown = shown.collect::<Vec<_>>().join(", ");
    let roles = match names.len().saturating_sub(MAX_NAMED) {
        _ if names.is_empty() => "admins seulement".to_owned(),
        0 => shown,
        others => format!("{shown} +{others}"),
    };
    format!("{} : {roles}", label(SettingKey::Allowed { action }))
}

fn history_text(history: HistoryMode) -> String {
    match history {
        HistoryMode::Full => "historique complet",
        HistoryMode::SinceJoin | HistoryMode::Unknown => "historique depuis l'arrivée seulement",
    }
    .to_owned()
}

fn formatting_text(formatting: ChannelFormatting) -> String {
    match formatting {
        ChannelFormatting::Enabled => "mise en forme activée",
        ChannelFormatting::Disabled => "mise en forme désactivée",
    }
    .to_owned()
}

/// « messages gardés 30 jours ».
pub(super) fn kept_text(what: &str, retention: Retention) -> String {
    match word::retention_days(retention) {
        Some(days) => format!("{what} gardés {days} jours"),
        None => format!("{what} gardés pour toujours"),
    }
}

fn bitrate_text(kbps: u32) -> String {
    format!("débit {kbps} kbit/s")
}

/// Name of a setting in the sentences.
fn label(key: SettingKey) -> &'static str {
    match key {
        SettingKey::Allowed { action } => match action {
            ChannelAction::View => "voir et rejoindre",
            ChannelAction::Write => "écrire",
            ChannelAction::React => "réagir",
            ChannelAction::SendFiles => "envoyer des fichiers",
            ChannelAction::MentionEveryone => "mentionner tout le monde",
            ChannelAction::Speak => "parler",
            ChannelAction::Share => "partager son écran",
            ChannelAction::Webcam => "allumer sa webcam",
            ChannelAction::Launch => "lancer musique et vidéos",
            ChannelAction::Control => "contrôler celles des autres",
        },
        SettingKey::History => "historique",
        SettingKey::Formatting => "mise en forme",
        SettingKey::KeepFiles => "durée de garde des fichiers",
        SettingKey::KeepMessages => "durée de garde des messages",
        SettingKey::Bitrate => "débit",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel_settings::Inherited;
    use disvoice_protocol::RoleName;

    fn names(names: &[&str]) -> RoleNames {
        RoleNames::new(names.iter().map(|name| RoleName::new(*name).unwrap()))
    }

    /// F604, F611: the plan text says what a setting becomes; a list written
    /// empty is for the admins alone, and is not one that follows.
    #[test]
    fn a_list_is_spelled_out_whether_empty_followed_or_long() {
        let with = |list: Inherited<RoleNames>| {
            let mut own = NamedOwn::default();
            *own.allowed.get_mut(ChannelAction::View) = list;
            own
        };
        let follows = with(Inherited::Follow);
        let closed = with(Inherited::Own(names(&[])));
        let long = with(Inherited::Own(names(&["A", "B", "C", "D", "E"])));
        assert_eq!(
            own_delta(&follows, &closed),
            "voir et rejoindre : admins seulement"
        );
        assert_eq!(
            own_delta(&closed, &follows),
            "voir et rejoindre comme au-dessus"
        );
        assert_eq!(own_delta(&follows, &long), "voir et rejoindre : A, B, C +2");
        assert_eq!(own_delta(&long, &long), "");
    }
}
