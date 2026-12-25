//! Text returned to the LLM by the storage tools (F255, F256, F262, F371):
//! the view of the storage, what a cleanup would remove and what it
//! removed. Pure functions; channel names and the time come from the
//! caller. Names chosen by members are data: quoted, without invisible
//! characters. Of the direct messages, only totals are told (F330).

use std::fmt::Write as _;

use disvoice_protocol::{
    ChannelId, ChannelName, CleanupAction, CleanupCount, DirectStorage, QuotaBytes, StorageReport,
    StoredFile, Timestamp,
};

use super::quote::quoted;

/// Name of a channel known to the session, if any.
pub(crate) type Names<'a> = &'a dyn Fn(ChannelId) -> Option<ChannelName>;

const DAY_MILLIS: i64 = 24 * 60 * 60 * 1000;

/// Result of `read_storage`; `now` dates the largest files.
pub(crate) fn storage(report: &StorageReport, names: Names<'_>, now: Timestamp) -> String {
    let mut text = String::from("Stockage du serveur :\n");
    for (what, value) in totals(report) {
        // Writing into a `String` cannot fail.
        let _ = writeln!(text, "- {what} : {value}");
    }
    text.push_str("\nPar canal :\n");
    if report.channels.is_empty() {
        text.push_str("- aucun message\n");
    }
    for channel in &report.channels {
        let count = CleanupCount {
            messages: channel.messages,
            files: channel.files,
            bytes: channel.bytes,
        };
        let label = channel_label(channel.channel_id, names);
        let _ = writeln!(text, "- {label} : {}", count_text(count));
    }
    text.push_str("\nPlus gros fichiers :\n");
    if report.largest.is_empty() {
        text.push_str("- aucun fichier\n");
    }
    for file in &report.largest {
        let _ = writeln!(text, "- {}", stored_file(file, names, now));
    }
    text
}

/// Sizes, free space and limits, line by line.
fn totals(report: &StorageReport) -> [(&'static str, String); 11] {
    let disk = if report.disk_total_bytes == 0 {
        "place inconnue sur ce système".to_owned()
    } else {
        format!(
            "{} libres sur {}",
            size(report.disk_free_bytes),
            size(report.disk_total_bytes)
        )
    };
    let limits = &report.limits;
    [
        ("base de données", size(report.database_bytes)),
        (
            "fichiers (banque de GIF comprise)",
            size(report.files_bytes),
        ),
        ("banque de GIF", size(report.gif_library_bytes)),
        (
            "messages privés (totaux seulement)",
            direct(report.direct_messages),
        ),
        ("photo du serveur", server_photo(report.server_photo_bytes)),
        (
            "thème du serveur (hors quota des membres)",
            server_theme(report.server_theme_bytes),
        ),
        (
            "aperçus de liens (hors quota des membres)",
            size(report.link_previews_bytes),
        ),
        ("disque du dossier de données", disk),
        (
            "taille maximale d'un fichier",
            size(limits.max_file_bytes.get()),
        ),
        (
            "quota total",
            quota(limits.total_quota_bytes, Some(report.files_bytes)),
        ),
        (
            "quota par membre (admins exceptés)",
            quota(limits.member_quota_bytes, None),
        ),
    ]
}

/// The line « Messages privés » (F369): totals only.
fn direct(storage: DirectStorage) -> String {
    let conversations = plural(storage.conversations, "conversation", "conversations");
    let count = CleanupCount {
        messages: storage.messages,
        files: storage.files,
        bytes: storage.bytes,
    };
    format!("{conversations}, {}", count_text(count))
}

/// Whether the server has a picture, and its weight (F371).
fn server_photo(bytes: u64) -> String {
    match bytes {
        0 => "aucune".to_owned(),
        bytes => size(bytes),
    }
}

/// Weight of the background image of the theme of the server (F512): its
/// values are in the database.
fn server_theme(bytes: u64) -> String {
    match bytes {
        0 => "aucune image".to_owned(),
        bytes => size(bytes),
    }
}

/// What a cleanup would remove, for a human: no instruction for the LLM
/// (F94, F262). `what` comes from [`target_text`].
pub(crate) fn preview(what: &str, count: CleanupCount) -> String {
    if count == CleanupCount::default() {
        return format!("Nettoyage : {what}. Rien ne partirait.");
    }
    format!(
        "Nettoyage : {what}. Rien n'est encore supprimé. Partirait : {}.",
        count_text(count)
    )
}

/// Result of `plan_cleanup`.
pub(crate) fn planned(what: &str, count: CleanupCount) -> String {
    let preview = preview(what, count);
    if count == CleanupCount::default() {
        return format!("{preview} Rien n'a été supprimé.");
    }
    format!(
        "{preview}\n\
         apply_cleanup le refusera sans allow_deletions à true : montrer ce plan à \
         l'utilisateur et obtenir son accord avant. Le serveur recalcule au moment \
         d'appliquer."
    )
}

/// Result of `apply_cleanup`.
pub(crate) fn cleaned(what: &str, count: CleanupCount) -> String {
    if count == CleanupCount::default() {
        return format!("Nettoyage fait : {what}. Rien n'est parti.");
    }
    format!("Nettoyage fait : {what}. Parti : {}.", count_text(count))
}

/// The cleanup in plain words; `file` is the targeted file when this
/// session knows it (from the largest files of the storage view).
pub(crate) fn target_text(
    target: CleanupAction,
    names: Names<'_>,
    file: Option<&StoredFile>,
) -> String {
    match target {
        CleanupAction::ChannelMessages { channel_id } => format!(
            "vider {} (tous ses messages, épinglés compris, et leurs fichiers)",
            channel_label(channel_id, names)
        ),
        CleanupAction::ChannelFiles { channel_id } => format!(
            "supprimer les fichiers de {} (les messages restent)",
            channel_label(channel_id, names)
        ),
        CleanupAction::FilesOlderThan { days } => format!(
            "supprimer les fichiers de plus de {} sur tout le serveur",
            plural(days.get(), "jour", "jours")
        ),
        CleanupAction::DirectMessagesOlderThan { days } => format!(
            "supprimer les messages privés de plus de {} (épinglés épargnés) et leurs fichiers",
            plural(days.get(), "jour", "jours")
        ),
        CleanupAction::File { file_id } => match file.filter(|file| file.file_id == file_id) {
            Some(file) => format!(
                "supprimer le fichier n° {file_id}, {} ({}), dans {}, envoyé par {}",
                quoted(file.name.as_str()),
                size(file.size.get()),
                channel_label(file.channel_id, names),
                quoted(file.author_nickname.as_str())
            ),
            None => format!(
                "supprimer le fichier n° {file_id} (nom, canal et auteur inconnus : il n'est \
                 pas parmi les plus gros fichiers)"
            ),
        },
    }
}

fn channel_label(channel_id: ChannelId, names: Names<'_>) -> String {
    match names(channel_id) {
        Some(name) => format!(
            "{} (channel_id {channel_id})",
            quoted(&format!("#{}", name.as_str()))
        ),
        None => format!("channel_id {channel_id} (nom inconnu)"),
    }
}

fn stored_file(file: &StoredFile, names: Names<'_>, now: Timestamp) -> String {
    format!(
        "file_id {} : {}, {}, dans {}, envoyé par {} {}",
        file.file_id,
        quoted(file.name.as_str()),
        size(file.size.get()),
        channel_label(file.channel_id, names),
        quoted(file.author_nickname.as_str()),
        age(file.created_at, now)
    )
}

/// Age of a file at `now`, in whole days; a date in the future (clock
/// gap between the server and this machine) reads « aujourd'hui ».
pub(crate) fn age(created_at: Timestamp, now: Timestamp) -> String {
    let days = now.0.saturating_sub(created_at.0).max(0) / DAY_MILLIS;
    match days.unsigned_abs() {
        0 => "aujourd'hui".to_owned(),
        days => format!("il y a {}", plural(days, "jour", "jours")),
    }
}

fn quota(quota: Option<QuotaBytes>, used: Option<u64>) -> String {
    match (quota, used) {
        (None, _) => "aucun".to_owned(),
        (Some(quota), None) => size(quota.get()),
        (Some(quota), Some(used)) => format!("{} ({} utilisés)", size(quota.get()), size(used)),
    }
}

/// What a cleanup removes, in French: « 312 messages, 85 fichiers,
/// 1,4 Gio ».
pub fn count_text(count: CleanupCount) -> String {
    format!(
        "{}, {}, {}",
        plural(count.messages, "message", "messages"),
        plural(count.files, "fichier", "fichiers"),
        size(count.bytes)
    )
}

/// French plural: singular for 0 and 1.
pub(crate) fn plural(count: u64, one: &str, many: &str) -> String {
    let word = if count > 1 { many } else { one };
    format!("{count} {word}")
}

/// Size in French, units of 1,024 written like the plan of the
/// configuration (« 10 Mio »), one decimal at most: « 812 o », « 1,4 Kio »,
/// « 10 Mio », « 1,4 Gio ».
pub(crate) fn size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["o", "Kio", "Mio", "Gio", "Tio"];
    let mut unit = 0;
    let mut scale: u128 = 1;
    let bytes = u128::from(bytes);
    // Next unit as soon as the rounded value would reach 1,024.
    while unit + 1 < UNITS.len() && (bytes * 10 + scale / 2) / scale >= 10_240 {
        unit += 1;
        scale *= 1024;
    }
    let tenths = (bytes * 10 + scale / 2) / scale;
    if unit == 0 || tenths.is_multiple_of(10) {
        format!("{} {}", tenths / 10, UNITS[unit])
    } else {
        format!("{},{} {}", tenths / 10, tenths % 10, UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_in_french() {
        assert_eq!(size(0), "0 o");
        assert_eq!(size(812), "812 o");
        assert_eq!(size(1023), "1023 o");
        assert_eq!(size(1024), "1 Kio");
        assert_eq!(size(1434), "1,4 Kio");
        assert_eq!(size(10 * 1024 * 1024), "10 Mio");
        assert_eq!(size(1_503_238_554), "1,4 Gio");
        assert_eq!(size(1024 * 1024 - 1), "1 Mio", "never « 1024 Kio »");
        assert_eq!(size(u64::MAX), "16777216 Tio");
    }

    #[test]
    fn counts_follow_the_french_plural() {
        let count = CleanupCount {
            messages: 312,
            files: 1,
            bytes: 0,
        };
        assert_eq!(count_text(count), "312 messages, 1 fichier, 0 o");
    }

    /// The age is counted in whole days from the time given by the caller.
    #[test]
    fn ages_are_told_in_days() {
        let now = Timestamp(100 * DAY_MILLIS);
        let at = |millis: i64| age(Timestamp(millis), now);
        assert_eq!(at(now.0), "aujourd'hui");
        assert_eq!(at(now.0 - DAY_MILLIS + 1), "aujourd'hui");
        assert_eq!(at(now.0 - DAY_MILLIS), "il y a 1 jour");
        assert_eq!(at(now.0 - 2 * DAY_MILLIS), "il y a 2 jours");
        assert_eq!(at(now.0 + 3 * DAY_MILLIS), "aujourd'hui", "future date");
        let far = age(Timestamp(i64::MIN), Timestamp(i64::MAX));
        assert!(far.starts_with("il y a "), "no overflow: {far}");
    }
}
