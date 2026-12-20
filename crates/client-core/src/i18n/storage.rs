//! "Storage" tab of the admin menu, cleanups, retention, quotas and alert
//! (F255 to F260), in French and in English. Both languages live here so
//! that the tasks of the V1.6 only meet on `i18n/mod.rs`.

use disvoice_protocol::{CleanupCount, Retention};

use super::Lang;
use super::files::size;
pub use labels::StorageLabel;
use labels::{english_retention, french_retention};
use previews::{english_preview, french_preview};

mod labels;
mod previews;

/// Storage request, named in a refusal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageAction {
    /// Reading the figures (F255).
    Read,
    /// Preview of a cleanup or of a retention (F256, F258).
    Preview,
    /// Cleanup (F256).
    Cleanup,
    /// Retention of a channel (F258).
    Retention,
    /// Maximum size and quotas (F259).
    Limits,
}

/// What a deletion removes, named in its preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    /// Every message of this channel (F256).
    ChannelMessages(String),
    /// The files of this channel (F256).
    ChannelFiles(String),
    /// The files older than these days (F256).
    OlderThan(u64),
    /// The direct messages older than these days, pinned spared (F370).
    DirectOlderThan(u64),
    /// This file (F256).
    File(String),
    /// What this retention of this channel removes at once (F258).
    Retention {
        /// Channel.
        channel: String,
        /// Files kept.
        files: Retention,
        /// Messages kept.
        messages: Retention,
    },
}

/// Sentence of the storage, with its parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageText {
    /// Refusal of the server: the request and the reason.
    Failed {
        /// Refused request.
        action: StorageAction,
        /// Reason.
        reason: String,
    },
    /// Free and total space of the disk; total 0: unknown.
    Disk {
        /// Free bytes.
        free: u64,
        /// Total bytes.
        total: u64,
    },
    /// Use of a quota; `None`: no quota.
    QuotaUse {
        /// Bytes used.
        used: u64,
        /// Quota, in bytes.
        quota: Option<u64>,
    },
    /// A quota alone (of each member, or set by the environment);
    /// `None`: no quota.
    Quota(Option<u64>),
    /// Weight of a channel.
    Channel {
        /// Messages.
        messages: u64,
        /// Files.
        files: u64,
        /// Bytes of its files.
        bytes: u64,
    },
    /// Weight of the direct messages, nothing of their content (F369).
    Direct(disvoice_protocol::DirectStorage),
    /// A file of the largest: channel, author, date.
    StoredFile {
        /// Channel name.
        channel: String,
        /// Author's nickname.
        author: String,
        /// Date, already written.
        date: String,
    },
    /// Preview of a deletion: what leaves, and whether it was asked
    /// again because the previous one had grown old.
    Preview {
        /// What is removed.
        removed: Removed,
        /// How much.
        count: CleanupCount,
        /// The previous preview had grown old.
        renewed: bool,
    },
    /// What really left with the last cleanup (`cleanup_applied`).
    Outcome(CleanupCount),
    /// A cleanup sent whose result is unknown: cut, or an answer that does
    /// not match; the figures are read again.
    Unknown {
        /// Why.
        reason: String,
    },
    /// Retention of a channel, on its button; "forever" for both reads
    /// "no automatic cleanup" (F270).
    RetentionSetting {
        /// Files kept.
        files: Retention,
        /// Messages kept.
        messages: Retention,
    },
}

impl StorageText {
    /// Text in the requested language.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => self.french(),
            Lang::En => self.english(),
        }
    }

    fn french(&self) -> String {
        let fr = Lang::Fr;
        match self {
            Self::Failed { action, reason } => {
                format!("{} impossible : {reason}", french_action(*action))
            }
            Self::Disk { total: 0, .. } => "place libre inconnue".to_owned(),
            Self::Disk { free, total } => {
                format!("{} libres sur {}", size(*free, fr), size(*total, fr))
            }
            Self::QuotaUse { quota: None, .. } | Self::Quota(None) => "aucun".to_owned(),
            Self::QuotaUse {
                used,
                quota: Some(quota),
            } => format!(
                "{} utilisés sur {} ({} %)",
                size(*used, fr),
                size(*quota, fr),
                share(*used, *quota)
            ),
            Self::Quota(Some(quota)) => size(*quota, fr),
            Self::Channel {
                messages,
                files,
                bytes,
            } => weight([*messages, *files, *bytes], ("fichier", "fichiers"), fr),
            Self::Direct(direct) => direct_weight(direct, fr),
            Self::StoredFile {
                channel,
                author,
                date,
            } => stored_file(channel, author, date),
            Self::Preview {
                removed,
                count,
                renewed,
            } => {
                let renewed = if *renewed { FR_RENEWED } else { "" };
                format!("{}{renewed}", french_preview(removed, *count))
            }
            Self::Outcome(count) => format!("Supprimé : {}.", amount(*count, fr)),
            Self::Unknown { reason } => {
                format!("Résultat de la suppression inconnu : {reason}. Les chiffres sont relus.")
            }
            Self::RetentionSetting {
                files: Retention::Forever,
                messages: Retention::Forever,
            } => "Rétention : aucun nettoyage automatique".to_owned(),
            Self::RetentionSetting { files, messages } => format!(
                "Rétention : fichiers {}, messages {}",
                french_retention(*files),
                french_retention(*messages)
            ),
        }
    }

    fn english(&self) -> String {
        let en = Lang::En;
        match self {
            Self::Failed { action, reason } => {
                format!("{} failed: {reason}", english_action(*action))
            }
            Self::Disk { total: 0, .. } => "free space unknown".to_owned(),
            Self::Disk { free, total } => {
                format!("{} free of {}", size(*free, en), size(*total, en))
            }
            Self::QuotaUse { quota: None, .. } | Self::Quota(None) => "none".to_owned(),
            Self::QuotaUse {
                used,
                quota: Some(quota),
            } => format!(
                "{} used of {} ({}%)",
                size(*used, en),
                size(*quota, en),
                share(*used, *quota)
            ),
            Self::Quota(Some(quota)) => size(*quota, en),
            Self::Channel {
                messages,
                files,
                bytes,
            } => weight([*messages, *files, *bytes], ("file", "files"), en),
            Self::Direct(direct) => direct_weight(direct, en),
            Self::StoredFile {
                channel,
                author,
                date,
            } => stored_file(channel, author, date),
            Self::Preview {
                removed,
                count,
                renewed,
            } => {
                let renewed = if *renewed { EN_RENEWED } else { "" };
                format!("{}{renewed}", english_preview(removed, *count))
            }
            Self::Outcome(count) => format!("Deleted: {}.", amount(*count, en)),
            Self::Unknown { reason } => {
                format!("Result of the deletion unknown: {reason}. The figures are read again.")
            }
            Self::RetentionSetting {
                files: Retention::Forever,
                messages: Retention::Forever,
            } => "Retention: no automatic cleanup".to_owned(),
            Self::RetentionSetting { files, messages } => format!(
                "Retention: files {}, messages {}",
                english_retention(*files),
                english_retention(*messages)
            ),
        }
    }
}

/// Added to a preview asked again before a confirmation.
const FR_RENEWED: &str = " Aperçu recalculé : vérifiez avant de confirmer.";
const EN_RENEWED: &str = " Preview worked out again: check before confirming.";

fn french_action(action: StorageAction) -> &'static str {
    match action {
        StorageAction::Read => "Lecture du stockage",
        StorageAction::Preview => "Aperçu",
        StorageAction::Cleanup => "Nettoyage",
        StorageAction::Retention => "Rétention",
        StorageAction::Limits => "Réglage des limites",
    }
}

fn english_action(action: StorageAction) -> &'static str {
    match action {
        StorageAction::Read => "Reading the storage",
        StorageAction::Preview => "Preview",
        StorageAction::Cleanup => "Cleanup",
        StorageAction::Retention => "Retention",
        StorageAction::Limits => "Setting the limits",
    }
}

/// A file of the largest: « #général · alice · 14/12/2026 09:55 ».
fn stored_file(channel: &str, author: &str, date: &str) -> String {
    format!("#{channel} · {author} · {date}")
}

/// Weight of a channel: « 1 240 messages · 312 fichiers · 1,4 Go ».
fn weight([messages, files, bytes]: [u64; 3], file: (&str, &str), lang: Lang) -> String {
    format!(
        "{} · {} · {}",
        counted(messages, ("message", "messages"), lang),
        counted(files, file, lang),
        size(bytes, lang)
    )
}

/// Weight of the direct messages: « 12 conversations · 1 240 messages ·
/// 85 fichiers · 310 Mo » (F369).
fn direct_weight(direct: &disvoice_protocol::DirectStorage, lang: Lang) -> String {
    let file = match lang {
        Lang::Fr => ("fichier", "fichiers"),
        Lang::En => ("file", "files"),
    };
    let conversations = counted(
        direct.conversations,
        ("conversation", "conversations"),
        lang,
    );
    let rest = weight([direct.messages, direct.files, direct.bytes], file, lang);
    format!("{conversations} · {rest}")
}

/// What a cleanup removes: « 312 fichiers, 1,4 Go », messages first when
/// some go; « rien » when nothing does.
pub fn amount(count: CleanupCount, lang: Lang) -> String {
    let (message, file, nothing) = match lang {
        Lang::Fr => (("message", "messages"), ("fichier", "fichiers"), "rien"),
        Lang::En => (("message", "messages"), ("file", "files"), "nothing"),
    };
    let mut parts = Vec::new();
    if count.messages > 0 {
        parts.push(counted(count.messages, message, lang));
    }
    if count.files > 0 || count.bytes > 0 {
        parts.push(counted(count.files, file, lang));
        parts.push(size(count.bytes, lang));
    }
    if parts.is_empty() {
        nothing.to_owned()
    } else {
        parts.join(", ")
    }
}

/// « 1 fichier », « 1 240 fichiers » (narrow no-break space in French,
/// comma in English).
fn counted(count: u64, (one, many): (&str, &str), lang: Lang) -> String {
    let word = if count == 1 { one } else { many };
    format!("{} {word}", grouped(count, lang))
}

/// Number with its thousands grouped.
fn grouped(count: u64, lang: Lang) -> String {
    let separator = match lang {
        Lang::Fr => '\u{202f}',
        Lang::En => ',',
    };
    let digits = count.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// Share used, rounded down and capped at 100, as the server rounds it.
fn share(used: u64, quota: u64) -> u64 {
    let share = u128::from(used) * 100 / u128::from(quota.max(1));
    u64::try_from(share.min(100)).unwrap_or(100)
}

/// Size as it is written back in a limit field: the largest unit it
/// fills exactly in tenths ("10 Mo", "1,5 Go"), else in bytes; read back
/// to the same bytes.
pub(crate) fn typed_size(bytes: u64, lang: Lang) -> String {
    let (units, separator) = match lang {
        Lang::Fr => (["To", "Go", "Mo", "Ko", "o"], ","),
        Lang::En => (["TB", "GB", "MB", "KB", "B"], "."),
    };
    for (shift, unit) in [40u32, 30, 20, 10].into_iter().zip(units) {
        let scaled = u128::from(bytes) * 10;
        let step = 1u128 << shift;
        if scaled >= step * 10 && scaled.is_multiple_of(step) {
            let tenths = scaled / step;
            return if tenths.is_multiple_of(10) {
                format!("{} {unit}", tenths / 10)
            } else {
                format!("{}{separator}{} {unit}", tenths / 10, tenths % 10)
            };
        }
    }
    format!("{bytes} {}", units[4])
}

#[cfg(test)]
#[path = "storage_tests.rs"]
mod tests;
