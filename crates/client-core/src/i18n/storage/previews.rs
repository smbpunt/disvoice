//! Previews of a deletion: what leaves, named, then how much.

use disvoice_protocol::CleanupCount;

use super::super::Lang;
use super::labels::{english_retention, french_retention};
use super::{Removed, amount, counted};

pub(super) fn french_preview(removed: &Removed, count: CleanupCount) -> String {
    let what = amount(count, Lang::Fr);
    match removed {
        Removed::ChannelMessages(channel) => {
            format!("Vider #{channel}, épinglés compris : {what}.")
        }
        Removed::ChannelFiles(channel) => {
            format!(
                "Supprimer les fichiers de #{channel} : {what}. Les messages avec du texte restent."
            )
        }
        Removed::OlderThan(days) => {
            let days = counted(*days, ("jour", "jours"), Lang::Fr);
            format!("Supprimer les fichiers de plus de {days} : {what}.")
        }
        Removed::DirectOlderThan(days) => {
            let days = counted(*days, ("jour", "jours"), Lang::Fr);
            format!("Supprimer les messages privés de plus de {days} : {what}.")
        }
        Removed::File(name) => format!("Supprimer « {name} » : {what}."),
        Removed::Retention {
            channel,
            files,
            messages,
        } => format!(
            "Garder les fichiers {} et les messages {} dans #{channel} supprime tout de suite : {what}.",
            french_retention(*files),
            french_retention(*messages)
        ),
    }
}

pub(super) fn english_preview(removed: &Removed, count: CleanupCount) -> String {
    let what = amount(count, Lang::En);
    match removed {
        Removed::ChannelMessages(channel) => {
            format!("Empty #{channel}, pinned included: {what}.")
        }
        Removed::ChannelFiles(channel) => {
            format!("Delete the files of #{channel}: {what}. Messages with text stay.")
        }
        Removed::OlderThan(days) => {
            let days = counted(*days, ("day", "days"), Lang::En);
            format!("Delete the files older than {days}: {what}.")
        }
        Removed::DirectOlderThan(days) => {
            let days = counted(*days, ("day", "days"), Lang::En);
            format!("Delete the direct messages older than {days}: {what}.")
        }
        Removed::File(name) => format!("Delete “{name}”: {what}."),
        Removed::Retention {
            channel,
            files,
            messages,
        } => format!(
            "Keeping files {} and messages {} in #{channel} deletes at once: {what}.",
            english_retention(*files),
            english_retention(*messages)
        ),
    }
}
