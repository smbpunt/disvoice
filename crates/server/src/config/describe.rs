//! Plain-language text of a change, for the plan (F88): « supprime #général
//! et ses 340 messages ».

use disvoice_protocol::{
    BanExpiry, ChannelAudience, ChannelFormatting, ChannelKind, ChannelName, CleanupCount,
    FilePolicy, HistoryMode, Position, PublicKey, QuotaBytes, Retention, SharePolicy,
    StorageLimits,
};

use super::datetime::from_timestamp;
use super::diff::{Change, Parent};
use super::document::{BanEntry, ChannelSettings, ConfigDocument};
use super::plan::MessageCounts;

mod features;

/// Sentence describing the change; `target` gives the name of the destination
/// categories, `counts` the number of messages lost.
pub(crate) fn describe(
    change: &Change,
    target: &ConfigDocument,
    counts: &dyn MessageCounts,
) -> String {
    match change {
        Change::RenameServer { from, to } => format!("renomme le serveur « {from} » en « {to} »"),
        Change::SetMaxUsers { from, to } => between(MAX_USERS, from.get(), to.get(), ""),
        Change::SetDefaultBitrate { from, to } => between(BITRATE, from.kbps(), to.kbps(), KBPS),
        Change::SetShareMaxBitrate { from, to } => {
            between(SHARE_BITRATE, from.kbps(), to.kbps(), KBPS)
        }
        Change::SetPriorityAttenuation { from, to } => features::attenuation_text(*from, *to),
        Change::SetStorageLimits { from, to } => storage_text(from, to),
        Change::SetGifLibrary { to, .. } => features::gif_library_text(*to).to_owned(),
        Change::SetProfileFeatures { from, to } => features::profile_text(*from, *to),
        Change::SetDirectFeatures { from, to } => features::direct_text(*from, *to),
        Change::SetDirectKeep { to, .. } => features::direct_keep_text(*to, counts.direct_cut()),
        Change::SetServerPhoto { to, .. } => features::server_photo_text(*to).to_owned(),
        Change::SetLinkPreviews { to, .. } => features::link_previews_text(*to).to_owned(),
        Change::SetLinkPreviewDomains { from, to } => features::preview_domains_text(from, to),
        Change::SetNetwork(_) => NETWORK.to_owned(),
        Change::AddAdmin(key) => format!("ajoute l'admin {}", short_key(key)),
        Change::RemoveAdmin(key) => format!("retire l'admin {}", short_key(key)),
        Change::Ban(ban) => ban_text(ban),
        Change::Unban(key) => format!("débannit {}", short_key(key)),
        Change::CreateCategory { name, .. } => format!("crée la catégorie « {name} »"),
        Change::RenameCategory { from, to, .. } => {
            format!("renomme la catégorie « {from} » en « {to} »")
        }
        Change::MoveCategory { name, position, .. } => {
            moved(&format!("la catégorie « {name} »"), *position, "")
        }
        Change::DeleteCategory { name, .. } => format!("supprime la catégorie « {name} »"),
        Change::CreateChannel {
            channel, parent, ..
        } => creation_text(channel, place(*parent, target)),
        Change::RenameChannel { from, to, .. } => {
            format!("renomme #{from} en #{to}, historique conservé")
        }
        Change::MoveChannel {
            name,
            parent,
            position,
            ..
        } => moved(&format!("#{name}"), *position, &place(*parent, target)),
        Change::UpdateChannel { id, name, from, to } => {
            update_text(name, (from, to), counts.retention_cut(*id))
        }
        Change::DeleteChannel { id, name } => deletion_text(name, counts.message_count(*id)),
    }
}

/// « crée le canal vocal #salon dans « Jeux », partage … ».
fn creation_text(channel: &super::document::ChannelEntry, place: String) -> String {
    let kind = kind_word(channel.settings.kind);
    let created = format!("crée le canal {kind} #{} {place}", channel.name);
    match channel.settings.kind {
        ChannelKind::Voice { share, .. } if share != SharePolicy::default() => {
            format!("{created}, {}", share_text(share))
        }
        ChannelKind::Voice { .. } | ChannelKind::Text => created,
    }
}

const NETWORK: &str = "modifie le réseau, pris en compte au prochain redémarrage seulement";
const MAX_USERS: &str = "le maximum d'utilisateurs";
const BITRATE: &str = "le débit par défaut";
const SHARE_BITRATE: &str = "le débit maximal d'un partage d'écran";
const KBPS: &str = " kbit/s";

/// « passe X de A à B ».
fn between(
    what: &str,
    from: impl std::fmt::Display,
    to: impl std::fmt::Display,
    unit: &str,
) -> String {
    format!("passe {what} de {from} à {to}{unit}")
}

/// « déplace X en position N [où] », position comptée à partir de 1.
fn moved(what: &str, position: Position, place: &str) -> String {
    let position = u64::from(position.0) + 1;
    format!("déplace {what} en position {position} {place}")
        .trim_end()
        .to_owned()
}

fn ban_text(ban: &BanEntry) -> String {
    let key = short_key(&ban.public_key);
    match ban.expiry {
        BanExpiry::Permanent => format!("bannit {key} définitivement"),
        BanExpiry::Until { at } => format!("bannit {key} jusqu'au {}", from_timestamp(at)),
    }
}

/// « supprime #général et ses 340 messages ».
fn deletion_text(name: &ChannelName, messages: u64) -> String {
    match messages {
        0 => format!("supprime #{name}, qui n'a aucun message"),
        1 => format!("supprime #{name} et son message"),
        count => format!("supprime #{name} et ses {count} messages"),
    }
}

/// « modifie #accueil : messages gardés 30 jours », followed by what a
/// shortened retention removes right away (F258).
fn update_text(
    name: &ChannelName,
    (from, to): (&ChannelSettings, &ChannelSettings),
    cut: CleanupCount,
) -> String {
    let changed = format!("modifie #{name} : {}", settings_delta(from, to).join(", "));
    let retention_changed =
        (from.keep_files, from.keep_messages) != (to.keep_files, to.keep_messages);
    if retention_changed && cut != CleanupCount::default() {
        format!("{changed} : supprime {}", removed_text(cut))
    } else {
        changed
    }
}

/// « 1240 messages et 85 fichiers » removed by a retention (F258).
fn removed_text(cut: CleanupCount) -> String {
    let plural = |count: u64, one: &str, many: &str| match count {
        1 => format!("1 {one}"),
        count => format!("{count} {many}"),
    };
    let messages = plural(cut.messages, "message", "messages");
    let files = plural(cut.files, "fichier", "fichiers");
    if cut.files == 0 {
        messages
    } else if cut.messages == 0 {
        files
    } else {
        format!("{messages} et {files}")
    }
}

/// Size in mebibytes, as the file writes it.
fn mebibytes(bytes: u64) -> String {
    let mib = bytes as f64 / (1024.0 * 1024.0);
    format!("{mib} Mio")
}

fn quota_text(quota: Option<QuotaBytes>) -> String {
    quota.map_or_else(|| "aucun".to_owned(), |quota| mebibytes(quota.get()))
}

/// « modifie le stockage : taille maximale d'un fichier 10 Mio → 20 Mio ».
fn storage_text(from: &StorageLimits, to: &StorageLimits) -> String {
    let mut parts = Vec::new();
    if from.max_file_bytes != to.max_file_bytes {
        let (old, new) = (from.max_file_bytes.get(), to.max_file_bytes.get());
        parts.push(format!(
            "taille maximale d'un fichier {} → {}",
            mebibytes(old),
            mebibytes(new)
        ));
    }
    let quotas = [
        ("quota total", from.total_quota_bytes, to.total_quota_bytes),
        (
            "quota par membre",
            from.member_quota_bytes,
            to.member_quota_bytes,
        ),
    ];
    for (what, old, new) in quotas {
        if old != new {
            parts.push(format!("{what} {} → {}", quota_text(old), quota_text(new)));
        }
    }
    if from.alert_percent != to.alert_percent {
        let (old, new) = (from.alert_percent.get(), to.alert_percent.get());
        parts.push(format!("seuil d'alerte {old} % → {new} %"));
    }
    format!("modifie le stockage : {}", parts.join(", "))
}

/// « messages gardés 30 jours ».
fn kept_text(what: &str, retention: Retention) -> String {
    match super::vocabulary::retention_days(retention) {
        Some(days) => format!("{what} gardés {days} jours"),
        None => format!("{what} gardés pour toujours"),
    }
}

/// Abbreviated key: first four and last four characters.
fn short_key(key: &PublicKey) -> String {
    let hex = key.to_hex();
    let start = hex.get(..4).unwrap_or_default();
    let end = hex.get(hex.len().saturating_sub(4)..).unwrap_or_default();
    format!("{start}…{end}")
}

fn kind_word(kind: ChannelKind) -> &'static str {
    match kind {
        ChannelKind::Voice { .. } => "vocal",
        ChannelKind::Text => "texte",
    }
}

/// « hors catégorie » ou « dans « Jeux » ».
fn place(parent: Parent, target: &ConfigDocument) -> String {
    let categories = target.categories();
    let category = match parent {
        Parent::Root => return "hors catégorie".to_owned(),
        Parent::Category(id) => categories.iter().find(|c| c.id == Some(id)),
        Parent::NewCategory(position) => usize::try_from(position.0)
            .ok()
            .and_then(|index| categories.get(index)),
    };
    category.map_or_else(
        || "dans une catégorie".to_owned(),
        |category| format!("dans « {} »", category.name),
    )
}

/// What changes in the settings of a channel.
fn settings_delta(from: &ChannelSettings, to: &ChannelSettings) -> Vec<String> {
    let mut parts = kind_delta(from.kind, to.kind);
    if from.history != to.history {
        parts.push(match to.history {
            HistoryMode::Full => "historique complet pour tous".to_owned(),
            HistoryMode::SinceJoin => "historique depuis l'arrivée seulement".to_owned(),
        });
    }
    if from.audience != to.audience {
        parts.push(match to.audience {
            ChannelAudience::Everyone => "ouvert à tout le monde".to_owned(),
            ChannelAudience::Admins => "réservé aux admins".to_owned(),
        });
    }
    if from.formatting != to.formatting {
        parts.push(match to.formatting {
            ChannelFormatting::Enabled => "mise en forme activée".to_owned(),
            ChannelFormatting::Disabled => "mise en forme désactivée".to_owned(),
        });
    }
    if from.files != to.files {
        parts.push(match to.files {
            FilePolicy::Everyone => "fichiers envoyés par tout le monde".to_owned(),
            FilePolicy::Admins => "fichiers envoyés par les admins seulement".to_owned(),
            FilePolicy::Nobody => "aucun fichier envoyé".to_owned(),
        });
    }
    if from.keep_messages != to.keep_messages {
        parts.push(kept_text("messages", to.keep_messages));
    }
    if from.keep_files != to.keep_files {
        parts.push(kept_text("fichiers", to.keep_files));
    }
    parts
}

/// What changes in the kind of a channel: bitrate and right to share.
fn kind_delta(from: ChannelKind, to: ChannelKind) -> Vec<String> {
    match (from, to) {
        (ChannelKind::Text, ChannelKind::Text) => Vec::new(),
        (
            ChannelKind::Voice {
                bitrate: old,
                share: old_share,
            },
            ChannelKind::Voice { bitrate, share },
        ) => {
            let mut parts = Vec::new();
            if old != bitrate {
                parts.push(format!("débit {} → {} kbit/s", old.kbps(), bitrate.kbps()));
            }
            if old_share != share {
                parts.push(share_text(share).to_owned());
            }
            parts
        }
        (ChannelKind::Text, ChannelKind::Voice { bitrate, share }) => {
            vec![
                format!("devient vocal à {} kbit/s", bitrate.kbps()),
                share_text(share).to_owned(),
            ]
        }
        (ChannelKind::Voice { .. }, ChannelKind::Text) => vec!["devient texte".to_owned()],
    }
}

/// Sharing right, in plain language (F119).
fn share_text(share: SharePolicy) -> &'static str {
    match share {
        SharePolicy::Everyone => "partage d'écran ouvert à tous",
        SharePolicy::Admins => "partage d'écran réservé aux admins",
        SharePolicy::Nobody => "partage d'écran interdit",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::Bitrate;

    /// F119: the plan text states the sharing right of a channel that
    /// becomes voice, or whose right changes.
    #[test]
    fn share_right_is_spelled_out() {
        let voice = |share| ChannelKind::Voice {
            bitrate: Bitrate::DEFAULT,
            share,
        };
        let became = kind_delta(ChannelKind::Text, voice(SharePolicy::Nobody));
        assert_eq!(
            became,
            ["devient vocal à 64 kbit/s", "partage d'écran interdit"]
        );
        let changed = kind_delta(voice(SharePolicy::Everyone), voice(SharePolicy::Admins));
        assert_eq!(changed, ["partage d'écran réservé aux admins"]);
        assert!(kind_delta(voice(SharePolicy::Admins), voice(SharePolicy::Admins)).is_empty());
    }

    /// F236: the plan text states the new file setting of a channel.
    #[test]
    fn file_setting_is_spelled_out() {
        let settings = |files| ChannelSettings {
            kind: ChannelKind::Text,
            history: HistoryMode::SinceJoin,
            audience: ChannelAudience::Everyone,
            formatting: ChannelFormatting::Enabled,
            files,
            keep_files: Retention::Forever,
            keep_messages: Retention::Forever,
        };
        let closed = settings_delta(
            &settings(FilePolicy::Everyone),
            &settings(FilePolicy::Nobody),
        );
        assert_eq!(closed, ["aucun fichier envoyé"]);
        let admins = settings_delta(&settings(FilePolicy::Nobody), &settings(FilePolicy::Admins));
        assert_eq!(admins, ["fichiers envoyés par les admins seulement"]);
        let same = settings(FilePolicy::Admins);
        assert!(settings_delta(&same, &same).is_empty());
    }

    /// F258: a shortened retention that removes something right away says
    /// what leaves; the storage limits say what changes.
    #[test]
    fn retention_and_storage_are_spelled_out() {
        let cut = |messages, files| CleanupCount {
            messages,
            files,
            bytes: 0,
        };
        assert_eq!(removed_text(cut(1240, 85)), "1240 messages et 85 fichiers");
        assert_eq!(removed_text(cut(1, 0)), "1 message");
        assert_eq!(removed_text(cut(0, 1)), "1 fichier");
        assert_eq!(
            kept_text("messages", Retention::Days30),
            "messages gardés 30 jours"
        );
        let limits = crate::files::default_limits();
        let quota = StorageLimits {
            total_quota_bytes: QuotaBytes::new(512 * 1024 * 1024).ok(),
            member_quota_bytes: QuotaBytes::new(1024 * 1024 + 512 * 1024).ok(),
            ..limits
        };
        assert_eq!(
            storage_text(&limits, &quota),
            "modifie le stockage : quota total aucun → 512 Mio, quota par membre aucun → 1.5 Mio"
        );
        let threshold = StorageLimits {
            alert_percent: disvoice_protocol::AlertPercent::new(90).unwrap(),
            ..limits
        };
        assert_eq!(
            storage_text(&limits, &threshold),
            "modifie le stockage : seuil d'alerte 80 % → 90 %"
        );
    }
}
