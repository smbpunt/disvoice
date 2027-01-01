//! Plain-language text of a change, for the plan (F88): « supprime #général
//! et ses 340 messages ».

use disvoice_protocol::{
    BanExpiry, ChannelName, CleanupCount, MAX_CHANGE_SUMMARY_CHARS, Position, PublicKey,
    QuotaBytes, StorageLimits,
};

use super::datetime::from_timestamp;
use super::diff::{Change, Parent};
use super::document::{BanEntry, ConfigDocument};
use super::plan::{ServerFacts, cut_by};

pub(crate) use roles::{exposure_text, more_exposures_text};

mod features;
mod roles;
mod settings;
mod video;

/// Sentence describing the change, and what a retention that it shortens removes
/// right away (F258); `target` gives the name of the destination categories,
/// `facts` the number of messages lost. Cut to what the protocol carries.
pub(crate) fn describe(
    change: &Change,
    target: &ConfigDocument,
    facts: &dyn ServerFacts,
) -> String {
    let text = sentence(change, target, facts);
    let cut = match change {
        // Its sentence already says it.
        Change::SetDirectKeep { .. } => CleanupCount::default(),
        change => cut_by(change, target, facts),
    };
    let removed = match cut == CleanupCount::default() {
        true => String::new(),
        false => format!(" : supprime {}", removed_text(cut)),
    };
    let room = MAX_CHANGE_SUMMARY_CHARS.saturating_sub(removed.chars().count());
    shortened(text, room) + &removed
}

/// `text`, its end replaced by « … » beyond `room` characters.
fn shortened(text: String, room: usize) -> String {
    if text.chars().count() <= room {
        return text;
    }
    let kept: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

fn sentence(change: &Change, target: &ConfigDocument, facts: &dyn ServerFacts) -> String {
    match change {
        Change::RenameServer { from, to } => format!("renomme le serveur « {from} » en « {to} »"),
        Change::SetMaxUsers { from, to } => between(MAX_USERS, from.get(), to.get(), ""),
        Change::Role(change) => roles::sentence(change, facts),
        Change::SetDefaults { from, to } => {
            format!(
                "modifie tous les canaux : {}",
                settings::defaults_delta(from, to)
            )
        }
        Change::SetVideoLimits { from, to } => video::limits_text(*from, *to),
        Change::SetPriorityAttenuation { from, to } => features::attenuation_text(*from, *to),
        Change::SetStorageLimits { from, to } => storage_text(from, to),
        Change::SetGifLibrary { to, .. } => features::gif_library_text(*to).to_owned(),
        Change::SetProfileFeatures { from, to } => features::profile_text(*from, *to),
        Change::SetDirectFeatures { from, to } => features::direct_text(*from, *to),
        Change::SetDirectKeep { to, .. } => features::direct_keep_text(*to, facts.direct_cut()),
        Change::SetServerPhoto { to, .. } => features::server_photo_text(*to).to_owned(),
        Change::SetLinkPreviews { to, .. } => features::link_previews_text(*to).to_owned(),
        Change::SetLinkPreviewDomains { from, to } => features::preview_domains_text(from, to),
        Change::SetPlayback { to, .. } => features::playback_text(*to).to_owned(),
        Change::SetCompanionKey { from, to } => features::companion_key_text(*from, *to),
        Change::SetNetwork(_) => NETWORK.to_owned(),
        Change::AddAdmin(key) => format!("ajoute l'admin {}", short_key(key)),
        Change::RemoveAdmin(key) => format!("retire l'admin {}", short_key(key)),
        Change::Ban(ban) => ban_text(ban),
        Change::Unban(key) => format!("débannit {}", short_key(key)),
        Change::CreateCategory { name, own, .. } => {
            settings::created(format!("crée la catégorie « {name} »"), own)
        }
        Change::UpdateCategory { name, from, to, .. } => {
            format!(
                "modifie la catégorie « {name} » : {}",
                settings::own_delta(from, to)
            )
        }
        Change::RenameCategory { from, to, .. } => {
            format!("renomme la catégorie « {from} » en « {to} »")
        }
        Change::MoveCategory { name, position, .. } => {
            moved(&format!("la catégorie « {name} »"), *position, "")
        }
        Change::DeleteCategory { name, .. } => format!("supprime la catégorie « {name} »"),
        Change::CreateChannel {
            channel, parent, ..
        } => settings::created_channel(channel, &place(*parent, target)),
        Change::RenameChannel { from, to, .. } => {
            format!("renomme #{from} en #{to}, historique conservé")
        }
        Change::MoveChannel {
            name,
            parent,
            position,
            ..
        } => moved(&format!("#{name}"), *position, &place(*parent, target)),
        Change::UpdateChannel { name, from, to, .. } => {
            format!("modifie #{name} : {}", settings::channel_delta(from, to))
        }
        Change::DeleteChannel { id, name } => deletion_text(name, facts.message_count(*id)),
    }
}

const NETWORK: &str = "modifie le réseau, pris en compte au prochain redémarrage seulement";
const KBPS: &str = " kbit/s";
const MAX_USERS: &str = "le maximum d'utilisateurs";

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

/// Abbreviated key: first four and last four characters.
fn short_key(key: &PublicKey) -> String {
    let hex = key.to_hex();
    let start = hex.get(..4).unwrap_or_default();
    let end = hex.get(hex.len().saturating_sub(4)..).unwrap_or_default();
    format!("{start}…{end}")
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

#[cfg(test)]
mod tests {
    use super::*;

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
