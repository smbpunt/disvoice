//! "Storage" tab of the admin menu and retention of a channel (F255 to
//! F259): state of the tab, of the deletion being shown and confirmed,
//! and pure rules (sizes typed, retention shortened, preview grown old).
//! The requests are built by the model; the server remains the sole judge
//! of rights, quotas and what leaves.

use std::time::{Duration, Instant};

use disvoice_protocol::{
    AlertPercent, ChannelId, CleanupAction, CleanupCount, CleanupTarget, Days, MaxFileSize,
    QuotaBytes, QuotaSource, Retention, StorageLimits, StorageReport,
};

use super::super::field_text::{Changes, FieldText, Revisions};
use super::super::focus::TotalQuotaEntry;
use crate::i18n::{Lang, StorageLabel, Translated, typed_size};

/// Age beyond which a preview is asked again rather than confirmed: the
/// protocol has no guard against a stale plan, files and messages age.
pub(crate) const PREVIEW_FRESH_FOR: Duration = Duration::from_secs(30);

/// Time a renewed preview whose count changed stays on screen before a
/// confirmation is taken.
pub(crate) const READ_HOLD: Duration = Duration::from_secs(1);

/// Largest quota the server stores (2^63 − 1 bytes).
const MAX_QUOTA_BYTES: u64 = i64::MAX as u64;

/// Deletion shown, then confirmed (F256, F258).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Removal {
    /// A cleanup of the tab.
    Cleanup(CleanupAction),
    /// A shorter retention for a channel: what it removes at once.
    Retention(RetentionDraft),
}

impl Removal {
    /// Target of its `plan_cleanup`.
    pub(crate) fn target(self) -> CleanupTarget {
        match self {
            Self::Cleanup(action) => action.into(),
            Self::Retention(draft) => CleanupTarget::Retention {
                channel_id: draft.channel,
                keep_files: draft.keep_files,
                keep_messages: draft.keep_messages,
            },
        }
    }
}

/// Where a deletion is, from its preview to its request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Stage {
    /// `plan_cleanup` sent under this number; `previous`: what the preview
    /// it replaces, grown old or outdated, said.
    Planning {
        asked: u64,
        previous: Option<CleanupCount>,
    },
    /// Preview shown, awaiting the confirmation.
    Shown(Preview),
    /// `apply_cleanup` sent under this number: it can no longer be
    /// cancelled, its result is always said.
    Applying(u64),
}

/// What the server said would leave, and when.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Preview {
    pub(crate) count: CleanupCount,
    pub(crate) at: Instant,
    /// Something happened since that may make more leave.
    pub(crate) outdated: bool,
    /// This preview replaces one that had grown old or was outdated.
    pub(crate) renewed: bool,
    /// A renewed preview whose count changed is confirmed only from then
    /// on: a double click cannot confirm what was not read.
    pub(crate) held_until: Instant,
}

impl Preview {
    /// Preview received at `at`, replacing one that said `previous`.
    pub(crate) fn new(count: CleanupCount, at: Instant, previous: Option<CleanupCount>) -> Self {
        let changed = previous.is_some_and(|previous| previous != count);
        Self {
            count,
            at,
            outdated: false,
            renewed: previous.is_some(),
            held_until: if changed { at + READ_HOLD } else { at },
        }
    }

    /// Must the preview be asked again before confirming?
    pub(crate) fn is_stale(&self, now: Instant) -> bool {
        self.outdated || now.saturating_duration_since(self.at) >= PREVIEW_FRESH_FOR
    }

    /// Is a confirmation taken now, or too early to have been read?
    pub(crate) fn accepts(&self, now: Instant) -> bool {
        now >= self.held_until
    }
}

/// Deletion being shown or confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Removing {
    pub(crate) removal: Removal,
    pub(crate) stage: Stage,
}

/// Retention chosen for a channel, not yet applied (F258).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetentionDraft {
    pub(crate) channel: ChannelId,
    pub(crate) keep_files: Retention,
    pub(crate) keep_messages: Retention,
}

/// State of the "Storage" tab and of the deletions of the admin menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct StoragePanel {
    /// Last figures read (F255).
    pub(crate) report: Option<Box<StorageReport>>,
    /// `fetch_storage` sent under this number.
    pub(crate) reading: Option<u64>,
    /// What really left with the last cleanup (`cleanup_applied`), or
    /// that its result is unknown or refused.
    pub(crate) outcome: Option<Translated>,
    pub(crate) removing: Option<Removing>,
    pub(crate) retention: Option<RetentionDraft>,
    pub(crate) max_file: FieldText,
    pub(crate) total_quota: FieldText,
    pub(crate) member_quota: FieldText,
    pub(crate) alert_percent: FieldText,
    pub(crate) days: FieldText,
    /// Age of the direct messages to purge (F370).
    pub(crate) direct_days: FieldText,
}

impl StoragePanel {
    pub(crate) fn new(revisions: &mut Revisions) -> Self {
        Self {
            report: None,
            reading: None,
            outcome: None,
            removing: None,
            retention: None,
            max_file: FieldText::written("", revisions),
            total_quota: FieldText::written("", revisions),
            member_quota: FieldText::written("", revisions),
            alert_percent: FieldText::written("", revisions),
            days: FieldText::written("30", revisions),
            direct_days: FieldText::written("365", revisions),
        }
    }

    /// Is a cleanup sent and awaiting its result?
    pub(crate) fn applying(&self) -> bool {
        matches!(
            self.removing,
            Some(Removing {
                stage: Stage::Applying(_),
                ..
            })
        )
    }

    /// Drops the deletion shown or being worked out; a cleanup sent stays.
    pub(crate) fn drop_preview(&mut self) -> bool {
        if self.applying() {
            return false;
        }
        self.removing.take().is_some()
    }

    /// Escape: drops the deletion shown, then the retention choice;
    /// `false` if there was neither. A cleanup sent is never cancelled.
    pub(crate) fn cancel(&mut self) -> bool {
        self.drop_preview() || self.retention.take().is_some()
    }

    /// Input in progress (F68): a deletion shown, a retention choice, or
    /// a limit typed.
    pub(crate) fn changes(&self) -> Changes {
        let busy = self.removing.is_some() || self.retention.is_some();
        self.limit_fields()
            .into_iter()
            .fold(Changes::when(busy), |changes, field| {
                changes.or(field.changes())
            })
    }

    /// Figures received: the limits shown again, unless being typed.
    pub(crate) fn read(&mut self, report: StorageReport, revisions: &mut Revisions, lang: Lang) {
        let limits = report.limits;
        let rewrite = |field: &mut FieldText, text: String, revisions: &mut Revisions| {
            if field.changes() == Changes::Untouched {
                field.write(&text, revisions);
            }
        };
        rewrite(
            &mut self.max_file,
            typed_size(limits.max_file_bytes.get(), lang),
            revisions,
        );
        let quota = |quota: Option<QuotaBytes>| quota.map(|q| typed_size(q.get(), lang));
        rewrite(
            &mut self.total_quota,
            quota(limits.total_quota_bytes).unwrap_or_default(),
            revisions,
        );
        rewrite(
            &mut self.member_quota,
            quota(limits.member_quota_bytes).unwrap_or_default(),
            revisions,
        );
        rewrite(
            &mut self.alert_percent,
            limits.alert_percent.get().to_string(),
            revisions,
        );
        self.report = Some(Box::new(report));
    }

    /// The fields of the limits, in screen order.
    pub(crate) fn limit_fields(&self) -> [&FieldText; 4] {
        [
            &self.max_file,
            &self.total_quota,
            &self.member_quota,
            &self.alert_percent,
        ]
    }

    /// Total quota typed, or set by the environment of the server and
    /// shown without a field (F271); typed before the figures are read.
    pub(crate) fn total_quota_entry(&self) -> TotalQuotaEntry {
        match self
            .report
            .as_deref()
            .map(|report| report.total_quota_source)
        {
            Some(QuotaSource::Environment) => TotalQuotaEntry::Locked,
            Some(QuotaSource::Settings) | None => TotalQuotaEntry::Typed,
        }
    }

    /// Limits typed, checked as the protocol types them, from the figures
    /// `report` read: a total quota set by the environment is sent back
    /// as the server has it, whatever its field says (F271).
    pub(crate) fn typed_limits(
        &self,
        report: &StorageReport,
    ) -> Result<StorageLimits, StorageLabel> {
        let (total, kept) = match self.total_quota_entry() {
            TotalQuotaEntry::Typed => (self.total_quota.text(), None),
            TotalQuotaEntry::Locked => ("", Some(report.limits.total_quota_bytes)),
        };
        let limits = parse_limits(self.max_file.text(), total, self.member_quota.text())?;
        Ok(StorageLimits {
            total_quota_bytes: kept.unwrap_or(limits.total_quota_bytes),
            alert_percent: parse_alert_percent(self.alert_percent.text())?,
            ..limits
        })
    }
}

/// Does `new` keep less than `old`? "Forever" keeps the most.
pub(crate) fn shortens(old: Retention, new: Retention) -> bool {
    match (days(old), days(new)) {
        (_, None) => false,
        (None, Some(_)) => true,
        (Some(old), Some(new)) => new < old,
    }
}

/// Days kept; `None` for "forever".
fn days(retention: Retention) -> Option<u32> {
    match retention {
        Retention::Forever => None,
        Retention::Days7 => Some(7),
        Retention::Days30 => Some(30),
        Retention::Days90 => Some(90),
        Retention::Days365 => Some(365),
    }
}

/// The retention choices, in display order.
pub(crate) const RETENTIONS: [Retention; 5] = [
    Retention::Forever,
    Retention::Days7,
    Retention::Days30,
    Retention::Days90,
    Retention::Days365,
];

/// Size typed: a number, comma or point for decimals (",5" is a half),
/// then a unit (o, Ko, Mo, Go, To, B, KB, MB, GB, TB, or Kio, Mio, Gio,
/// Tio, KiB…; Mo when absent); units of 1,024 in every case.
pub(crate) fn parse_size(text: &str) -> Option<u64> {
    let text = text.trim();
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || c == ',' || c == '.'))
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(split);
    let shift = match unit.trim().to_lowercase().as_str() {
        "o" | "b" => 0,
        "ko" | "kb" | "k" | "kio" | "kib" => 10,
        "" | "mo" | "mb" | "m" | "mio" | "mib" => 20,
        "go" | "gb" | "g" | "gio" | "gib" => 30,
        "to" | "tb" | "t" | "tio" | "tib" => 40,
        _ => return None,
    };
    let bytes = thousandths(number)?.checked_mul(1u128 << shift)?;
    u64::try_from(bytes / 1000).ok()
}

/// Number typed, in thousandths: "1,5" gives 1,500; three decimals at
/// most.
fn thousandths(number: &str) -> Option<u128> {
    let mut parts = number.splitn(2, [',', '.']);
    let whole = parts.next()?;
    let fraction = parts.next().unwrap_or("");
    let whole: u128 = if whole.is_empty() && !fraction.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    if fraction.len() > 3 || !fraction.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let fraction: u128 = format!("{fraction:0<3}").parse().ok()?;
    whole.checked_mul(1000)?.checked_add(fraction)
}

/// Sizes typed, checked as the protocol types them; an empty quota is
/// "none". The alert threshold is not typed here: the default, replaced by
/// the one typed ([`StoragePanel::typed_limits`]). The server checks them
/// again.
pub(crate) fn parse_limits(
    max_file: &str,
    total: &str,
    member: &str,
) -> Result<StorageLimits, StorageLabel> {
    let max_file_bytes = parse_size(max_file)
        .and_then(|bytes| MaxFileSize::new(bytes).ok())
        .ok_or(StorageLabel::MaxFileRule)?;
    let quota = |text: &str| {
        if text.trim().is_empty() {
            return Ok(None);
        }
        parse_size(text)
            .filter(|bytes| *bytes <= MAX_QUOTA_BYTES)
            .and_then(|bytes| QuotaBytes::new(bytes).ok())
            .map(Some)
            .ok_or(StorageLabel::QuotaRule)
    };
    Ok(StorageLimits {
        max_file_bytes,
        total_quota_bytes: quota(total)?,
        member_quota_bytes: quota(member)?,
        alert_percent: AlertPercent::DEFAULT,
    })
}

/// Alert threshold typed, 1 to 100, with or without "%" (F267). The
/// server checks it again.
pub(crate) fn parse_alert_percent(text: &str) -> Result<AlertPercent, StorageLabel> {
    let text = text.trim();
    let number = text.strip_suffix('%').unwrap_or(text).trim_end();
    number
        .parse()
        .ok()
        .and_then(|percent| AlertPercent::new(percent).ok())
        .ok_or(StorageLabel::AlertRule)
}

/// Age typed for "files older than N days" or "direct messages older
/// than N days" (1 to 3,650).
pub(crate) fn parse_days(text: &str) -> Result<Days, StorageLabel> {
    text.trim()
        .parse()
        .ok()
        .and_then(|days| Days::new(days).ok())
        .ok_or(StorageLabel::DaysRule)
}

/// Text of a refusal, kept in both languages.
pub(crate) fn rule(label: StorageLabel) -> Translated {
    Translated::new(move |lang| label.text(lang).to_owned())
}

#[cfg(test)]
mod tests;
