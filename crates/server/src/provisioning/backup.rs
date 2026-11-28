//! Sauvegarde de la base avant une application qui supprime quelque chose
//! (F84) : copie horodatée dans `backups/`, les 10 plus récentes gardées.

use std::path::{Path, PathBuf};

use disvoice_protocol::Timestamp;

use crate::config::from_timestamp;
use crate::storage::StoreError;

/// Nombre de copies gardées.
pub(crate) const KEPT_BACKUPS: usize = 10;

/// Début et fin du nom d'une copie.
const PREFIX: &str = "disvoice-";
const SUFFIX: &str = ".sqlite";

/// Numéros de copie possibles dans une même milliseconde (trois chiffres).
const MAX_SEQUENCE: u32 = 1000;

/// Copie cohérente de toute la base dans un fichier neuf.
pub(crate) trait Snapshot {
    /// Écrit la copie ; le fichier ne doit pas exister.
    fn snapshot_into(&self, path: &Path) -> Result<(), StoreError>;
}

/// Échec de la sauvegarde : rien n'est appliqué.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BackupError {
    /// Dossier illisible ou copie impossible à écrire ou à effacer.
    #[error("sauvegarde de la base : {0}")]
    Io(#[from] std::io::Error),
    /// La base n'a pas pu se copier.
    #[error("sauvegarde de la base : {0}")]
    Store(#[from] StoreError),
}

/// Nom de la copie faite à `now` ; `sequence` départage deux copies de la
/// même milliseconde. L'ordre alphabétique des noms est l'ordre des dates.
pub(crate) fn backup_name(now: Timestamp, sequence: u32) -> String {
    let datetime = from_timestamp(now);
    let (date, time) = (datetime.date, datetime.time);
    let (year, month, day) = date.map_or((0, 0, 0), |d| (d.year, d.month, d.day));
    let (hour, minute, second, nanos) = time.map_or((0, 0, 0, 0), |t| {
        (
            t.hour,
            t.minute,
            t.second.unwrap_or(0),
            t.nanosecond.unwrap_or(0),
        )
    });
    let millis = nanos / 1_000_000;
    format!(
        "{PREFIX}{year:04}{month:02}{day:02}T{hour:02}{minute:02}{second:02}.{millis:03}Z-\
         {sequence:03}{SUFFIX}"
    )
}

/// Copies à effacer pour n'en garder que `keep`, les plus anciennes
/// d'abord. Les autres fichiers du dossier ne sont jamais visés.
pub(crate) fn stale_backups(names: &[String], keep: usize) -> Vec<String> {
    let mut backups: Vec<&String> = names
        .iter()
        .filter(|name| name.starts_with(PREFIX) && name.ends_with(SUFFIX))
        .collect();
    backups.sort();
    let excess = backups.len().saturating_sub(keep);
    backups.into_iter().take(excess).cloned().collect()
}

/// Sauvegarde la base dans `dir` puis efface les copies en trop ; rend le
/// chemin de la nouvelle copie. Opérations bloquantes : à exécuter dans le
/// thread de la base, avant la transaction.
pub(crate) fn back_up<S: Snapshot>(
    store: &S,
    dir: &Path,
    now: Timestamp,
) -> Result<PathBuf, BackupError> {
    std::fs::create_dir_all(dir)?;
    let path = (0..MAX_SEQUENCE)
        .map(|sequence| dir.join(backup_name(now, sequence)))
        .find(|path| !path.exists())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "trop de sauvegardes dans la même milliseconde",
            )
        })?;
    store.snapshot_into(&path)?;
    tracing::info!("base sauvegardée avant suppression dans {}", path.display());
    for stale in stale_backups(&file_names(dir)?, KEPT_BACKUPS) {
        std::fs::remove_file(dir.join(&stale))?;
        tracing::info!("ancienne sauvegarde effacée : {stale}");
    }
    Ok(path)
}

/// Noms des fichiers d'un dossier.
fn file_names(dir: &Path) -> Result<Vec<String>, std::io::Error> {
    let mut names = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        if let Ok(name) = entry?.file_name().into_string() {
            names.push(name);
        }
    }
    Ok(names)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_sort_by_date_then_sequence() {
        let name = backup_name(Timestamp(1_796_493_600_250), 0);
        assert_eq!(name, "disvoice-20261205T180000.250Z-000.sqlite");
        let mut names = [
            backup_name(Timestamp(1_796_493_600_250), 1),
            backup_name(Timestamp(1_000), 0),
            name.clone(),
        ];
        names.sort();
        assert_eq!(names[0], backup_name(Timestamp(1_000), 0));
        assert_eq!(names[1], name);
    }

    #[test]
    fn only_the_oldest_backups_beyond_the_limit_are_removed() {
        let mut names: Vec<String> = (0..12)
            .map(|second| backup_name(Timestamp(second * 1000), 0))
            .collect();
        names.push("disvoice.sqlite".to_owned());
        names.push("notes.txt".to_owned());
        names.reverse();
        let stale = stale_backups(&names, KEPT_BACKUPS);
        assert_eq!(
            stale,
            [
                backup_name(Timestamp(0), 0),
                backup_name(Timestamp(1000), 0)
            ]
        );
        assert!(stale_backups(&names[..5], KEPT_BACKUPS).is_empty());
    }
}
