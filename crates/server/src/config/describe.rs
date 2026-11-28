//! Texte en clair d'un changement, pour le plan (F88) : « supprime #général
//! et ses 340 messages ».

use disvoice_protocol::{
    BanExpiry, ChannelAudience, ChannelKind, ChannelName, HistoryMode, Position, PublicKey,
};

use super::datetime::from_timestamp;
use super::diff::{Change, Parent};
use super::document::{BanEntry, ChannelSettings, ConfigDocument};
use super::plan::MessageCounts;

/// Phrase qui décrit le changement ; `target` donne le nom des catégories
/// de destination, `counts` le nombre de messages perdus.
pub(crate) fn describe(
    change: &Change,
    target: &ConfigDocument,
    counts: &dyn MessageCounts,
) -> String {
    match change {
        Change::RenameServer { from, to } => format!("renomme le serveur « {from} » en « {to} »"),
        Change::SetMaxUsers { from, to } => between(MAX_USERS, from.get(), to.get(), ""),
        Change::SetDefaultBitrate { from, to } => between(BITRATE, from.kbps(), to.kbps(), KBPS),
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
        } => {
            let kind = kind_word(channel.settings.kind);
            format!(
                "crée le canal {kind} #{} {}",
                channel.name,
                place(*parent, target)
            )
        }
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
            format!("modifie #{name} : {}", settings_delta(from, to).join(", "))
        }
        Change::DeleteChannel { id, name } => deletion_text(name, counts.message_count(*id)),
    }
}

const NETWORK: &str = "modifie le réseau, pris en compte au prochain redémarrage seulement";
const MAX_USERS: &str = "le maximum d'utilisateurs";
const BITRATE: &str = "le débit par défaut";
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

/// Clé abrégée : quatre premiers et quatre derniers caractères.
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

/// Ce qui change dans les réglages d'un canal.
fn settings_delta(from: &ChannelSettings, to: &ChannelSettings) -> Vec<String> {
    let mut parts = Vec::new();
    match (from.kind, to.kind) {
        (ChannelKind::Text, ChannelKind::Text) => {}
        (ChannelKind::Voice { bitrate: old }, ChannelKind::Voice { bitrate: new }) => {
            if old != new {
                parts.push(format!("débit {} → {} kbit/s", old.kbps(), new.kbps()));
            }
        }
        (ChannelKind::Text, ChannelKind::Voice { bitrate }) => {
            parts.push(format!("devient vocal à {} kbit/s", bitrate.kbps()));
        }
        (ChannelKind::Voice { .. }, ChannelKind::Text) => parts.push("devient texte".to_owned()),
    }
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
    parts
}
