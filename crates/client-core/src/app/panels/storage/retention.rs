//! How long a channel keeps its files and its messages (F258): the durations
//! sent, those shown before they shorten something, and when both are over.

use disvoice_protocol::{ChannelId, ChannelInfo, Retention, SettingValue};

use super::{Removal, StoragePanel};

/// The retention choices, in display order.
pub(crate) const RETENTIONS: [Retention; 5] = [
    Retention::Forever,
    Retention::Days7,
    Retention::Days30,
    Retention::Days90,
    Retention::Days365,
];

/// Durations chosen for a channel (F258).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RetentionDraft {
    pub(crate) channel: ChannelId,
    pub(crate) keep_files: Retention,
    pub(crate) keep_messages: Retention,
}

/// Where a change of the durations stands. The server asks for an agreement to
/// shorter ones, whose identifier it gives (F614).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RetentionStep {
    /// Sent as soon as chosen: nothing was to be shown.
    Chosen,
    /// Sent once what it removes was shown, and confirmed.
    Confirmed,
    /// Sent again with the agreement to the same durations.
    Agreed,
}

impl RetentionDraft {
    /// The durations a channel has.
    pub(crate) fn of(channel: &ChannelInfo) -> Self {
        Self {
            channel: channel.id,
            keep_files: channel.keep_files,
            keep_messages: channel.keep_messages,
        }
    }

    /// Does one of the two become shorter with `new`?
    pub(crate) fn is_shortened_by(self, new: Self) -> bool {
        shortens(self.keep_files, new.keep_files) || shortens(self.keep_messages, new.keep_messages)
    }

    /// What has to be set to go from these durations to `new`.
    pub(crate) fn changed_to(self, new: Self) -> impl Iterator<Item = SettingValue> {
        let files = (self.keep_files != new.keep_files).then_some(SettingValue::KeepFiles {
            keep_files: new.keep_files,
        });
        let messages =
            (self.keep_messages != new.keep_messages).then_some(SettingValue::KeepMessages {
                keep_messages: new.keep_messages,
            });
        files.into_iter().chain(messages)
    }

    /// Is exactly one of the two another one?
    fn differs_by_one(self, other: Self) -> bool {
        (self.keep_files != other.keep_files) != (self.keep_messages != other.keep_messages)
    }
}

impl StoragePanel {
    /// The shorter durations being shown before they are applied.
    pub(crate) fn retention_shown(&self) -> Option<RetentionDraft> {
        match self.removing?.removal {
            Removal::Retention(draft) => Some(draft),
            Removal::Cleanup(_) => None,
        }
    }

    /// Drops what shorter durations would remove, if it is shown.
    pub(crate) fn drop_retention_preview(&mut self) {
        if self.retention_shown().is_some() {
            self.removing = None;
        }
    }

    /// The durations of a channel, as the server has them or as they were
    /// last sent.
    pub(crate) fn durations(&self, channel: &ChannelInfo) -> RetentionDraft {
        let mut sent = self.retention_sent.iter().copied();
        sent.find(|sent| sent.channel == channel.id)
            .unwrap_or_else(|| RetentionDraft::of(channel))
    }

    /// Durations sent: those of the channel until its layout shows them.
    pub(crate) fn await_retention(&mut self, sent: RetentionDraft) {
        self.retention_sent
            .retain(|other| other.channel != sent.channel);
        self.retention_sent.push(sent);
    }

    /// Does the server still have to answer to shorter durations confirmed for
    /// this channel?
    pub(crate) fn is_shortening(&self, channel: ChannelId) -> bool {
        let confirmed = self.retention_confirmed;
        confirmed.is_some_and(|confirmed| confirmed.channel == channel)
    }

    /// The server answered for good about these durations.
    pub(crate) fn retention_settled(&mut self, sent: RetentionDraft) {
        if self.retention_confirmed == Some(sent) {
            self.retention_confirmed = None;
        }
    }

    /// Have other durations been sent for the same channel since these?
    pub(crate) fn has_replaced(&self, sent: RetentionDraft) -> bool {
        let mut since = self.retention_sent.iter();
        since.any(|other| other.channel == sent.channel && *other != sent)
    }

    /// The server refused these; others sent since are still awaited. What
    /// shorter ones would remove was counted from them: it is dropped.
    pub(crate) fn retention_refused(&mut self, refused: RetentionDraft) {
        let sent = self.retention_sent.len();
        self.retention_sent.retain(|other| *other != refused);
        let shown = self.retention_shown().map(|shown| shown.channel);
        if self.retention_sent.len() < sent && shown == Some(refused.channel) {
            self.removing = None;
        }
    }

    /// The server said something: `channel` finds what it now has. Durations
    /// sent and applied are awaited no longer; what shorter ones would remove
    /// is no longer shown once the channel is gone, or once its durations
    /// have changed so that confirming would undo another change.
    pub(crate) fn follow_retention<'a>(
        &mut self,
        channel: impl Fn(ChannelId) -> Option<&'a ChannelInfo>,
    ) {
        self.retention_sent.retain(|sent| {
            channel(sent.channel).is_some_and(|info| RetentionDraft::of(info) != *sent)
        });
        let Some(shown) = self.retention_shown() else {
            return;
        };
        let mut sent = self.retention_sent.iter();
        let waits = sent.any(|sent| sent.channel == shown.channel);
        let holds = channel(shown.channel)
            .is_some_and(|info| waits || RetentionDraft::of(info).differs_by_one(shown));
        if !holds {
            self.removing = None;
        }
    }
}

/// Does `new` keep less than `old`? "Forever" keeps the most.
pub(super) fn shortens(old: Retention, new: Retention) -> bool {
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
