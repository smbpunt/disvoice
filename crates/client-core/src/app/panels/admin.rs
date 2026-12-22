//! Admin menu (F13, F26, F40, F41, F57, F73, F119, F199): state of the
//! forms and pure rules (bitrate step, ban duration,
//! positions, settings of a channel). The requests are built by the
//! model; the server remains the sole judge.

use disvoice_protocol::{
    BanDuration, BanSeconds, Bitrate, CategoryId, CategoryInfo, ChannelAudience, ChannelFormatting,
    HistoryMode, MAX_BITRATE_KBPS, MIN_BITRATE_KBPS, Position, ServerName, SharePolicy, UserId,
};

use super::super::field_text::{Changes, FieldText, Revisions};
use super::super::focus::{BanEntry, Form, GifRenaming, Renaming};
use super::super::intent::{AdminTab, AdminTarget, BanChoice, Field, Step};
use super::super::view::ChannelKindView;
use super::previews::PreviewsPanel;
use super::storage::StoragePanel;
use crate::i18n::{AdminLabel, Translated};
use crate::servers::ServerId;

/// Bitrate step of a voice channel, in kbit/s (F26).
const BITRATE_STEP: u32 = 16;

/// Ban being prepared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BanDraft {
    pub(crate) user: UserId,
    pub(crate) choice: BanChoice,
    pub(crate) custom: FieldText,
    pub(crate) error: Option<Translated>,
}

/// Action destructrice en attente de confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pending {
    Delete(AdminTarget),
    Kick(UserId),
}

/// Admin menu of a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdminPanel {
    pub(crate) server: ServerId,
    pub(crate) tab: AdminTab,
    pub(crate) new_category: FieldText,
    pub(crate) new_channel: FieldText,
    pub(crate) new_kind: ChannelKindView,
    pub(crate) new_parent: Option<CategoryId>,
    pub(crate) rename: Option<(AdminTarget, FieldText)>,
    pub(crate) server_name: FieldText,
    pub(crate) server_password: FieldText,
    pub(crate) ban: Option<BanDraft>,
    pub(crate) pending: Option<Pending>,
    /// GIF being renamed and the name typed (F251).
    pub(crate) gif_rename: Option<(disvoice_protocol::GifId, FieldText)>,
    /// Last server refusal or input error, rendered in the displayed
    /// language.
    pub(crate) error: Option<Translated>,
    /// "Storage" tab, cleanups and retention (F255 to F259).
    pub(crate) storage: StoragePanel,
    /// "Link previews" tab (F398, F399).
    pub(crate) previews: PreviewsPanel,
}

/// Fields of the admin menu.
pub(crate) fn owns(field: Field) -> bool {
    match field {
        Field::NewCategory
        | Field::NewChannel
        | Field::Rename
        | Field::ServerName
        | Field::ServerPassword
        | Field::BanDuration
        | Field::GifName
        | Field::StorageMaxFile
        | Field::StorageTotalQuota
        | Field::StorageMemberQuota
        | Field::StorageAlertPercent
        | Field::CleanupDays
        | Field::CleanupDirectDays
        | Field::PreviewAllowedDomain
        | Field::PreviewBlockedDomain => true,
        Field::MemberQuery
        | Field::GroupName
        | Field::Host
        | Field::Port
        | Field::Nickname
        | Field::Password
        | Field::PromptPassword
        | Field::Composer
        | Field::IdentityPath
        | Field::AdminToken
        | Field::FolderName
        | Field::EmojiSearch
        | Field::Search
        | Field::MemberNickname
        | Field::ProfileNickname
        | Field::ProfileTagline
        | Field::ProfileLink => false,
    }
}

impl AdminPanel {
    pub(crate) fn new(server: ServerId, name: &ServerName, revisions: &mut Revisions) -> Self {
        Self {
            server,
            tab: AdminTab::Channels,
            new_category: FieldText::written("", revisions),
            new_channel: FieldText::written("", revisions),
            new_kind: ChannelKindView::Text,
            new_parent: None,
            rename: None,
            server_name: FieldText::written(name.as_str(), revisions),
            server_password: FieldText::written("", revisions),
            ban: None,
            pending: None,
            gif_rename: None,
            error: None,
            storage: StoragePanel::new(revisions),
            previews: PreviewsPanel::new(revisions),
        }
    }

    /// Edited field of the menu, if it exists at the moment.
    pub(crate) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        match field {
            Field::NewCategory => Some(&mut self.new_category),
            Field::NewChannel => Some(&mut self.new_channel),
            Field::Rename => self.rename.as_mut().map(|(_, text)| text),
            Field::ServerName => Some(&mut self.server_name),
            Field::ServerPassword => Some(&mut self.server_password),
            Field::BanDuration => self.ban.as_mut().map(|ban| &mut ban.custom),
            Field::GifName => self.gif_rename.as_mut().map(|(_, text)| text),
            Field::StorageMaxFile => Some(&mut self.storage.max_file),
            Field::StorageTotalQuota => Some(&mut self.storage.total_quota),
            Field::StorageMemberQuota => Some(&mut self.storage.member_quota),
            Field::StorageAlertPercent => Some(&mut self.storage.alert_percent),
            Field::CleanupDays => Some(&mut self.storage.days),
            Field::CleanupDirectDays => Some(&mut self.storage.direct_days),
            Field::PreviewAllowedDomain => Some(&mut self.previews.allowed),
            Field::PreviewBlockedDomain => Some(&mut self.previews.blocked),
            Field::MemberQuery
            | Field::GroupName
            | Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::FolderName
            | Field::EmojiSearch
            | Field::Search
            | Field::MemberNickname
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink => None,
        }
    }

    /// Escape: cancels the confirmation, the ban or the rename in
    /// progress; `false` if there was nothing (the menu then closes).
    pub(crate) fn cancel(&mut self) -> bool {
        self.error = None;
        if self.pending.take().is_some() || self.ban.take().is_some() || self.storage.cancel() {
            return true;
        }
        self.rename.take().is_some() || self.gif_rename.take().is_some()
    }

    /// Does the menu have an input in progress (F68): modified field, rename,
    /// ban or confirmation open? The type and category of the
    /// next channel are not: they stay chosen after a
    /// creation, and are rechosen with a click.
    pub(crate) fn changes(&self) -> Changes {
        let in_progress = self.rename.is_some()
            || self.gif_rename.is_some()
            || self.ban.is_some()
            || self.pending.is_some();
        [
            &self.new_category,
            &self.new_channel,
            &self.server_name,
            &self.server_password,
        ]
        .into_iter()
        .fold(Changes::when(in_progress), |changes, field| {
            changes.or(field.changes())
        })
        .or(self.storage.changes())
        .or(self.previews.changes())
    }

    /// Form of the displayed tab, for the keyboard (F71).
    pub(crate) fn form(&self) -> Form {
        match self.tab {
            AdminTab::Channels => Form::AdminChannels(match self.rename {
                None => Renaming::Nothing,
                Some((AdminTarget::Category(_), _)) => Renaming::Category,
                Some((AdminTarget::Channel(_), _)) => Renaming::Channel,
            }),
            AdminTab::Members => Form::AdminMembers(match &self.ban {
                Some(ban) if ban.choice == BanChoice::Custom => BanEntry::Shown,
                Some(_) | None => BanEntry::Hidden,
            }),
            AdminTab::Server => Form::AdminServer,
            AdminTab::Gifs => Form::AdminGifs(match self.gif_rename {
                None => GifRenaming::Hidden,
                Some(_) => GifRenaming::Shown,
            }),
            AdminTab::Storage => Form::AdminStorage(self.storage.total_quota_entry()),
            AdminTab::LinkPreviews => Form::AdminPreviews,
        }
    }

    /// Prepares the ban of a user.
    pub(crate) fn start_ban(&mut self, user: UserId, revisions: &mut Revisions) {
        self.pending = None;
        self.ban = Some(BanDraft {
            user,
            choice: BanChoice::Day,
            custom: FieldText::written("", revisions),
            error: None,
        });
    }
}

/// Next bitrate of a voice channel, in steps of 16 kbit/s within 32–128 (F26);
/// `None` at the limit.
pub(crate) fn step_bitrate(current: Bitrate, step: Step) -> Option<Bitrate> {
    let kbps = current.kbps();
    let next = match step {
        Step::Up => (kbps / BITRATE_STEP + 1) * BITRATE_STEP,
        Step::Down => kbps.div_ceil(BITRATE_STEP).saturating_sub(1) * BITRATE_STEP,
    };
    let next = next.clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS);
    (next != kbps)
        .then(|| Bitrate::from_kbps(next).ok())
        .flatten()
}

/// History offered by a channel's button: the other setting (F57).
pub(crate) fn other_history(current: HistoryMode) -> HistoryMode {
    match current {
        HistoryMode::Full => HistoryMode::SinceJoin,
        HistoryMode::SinceJoin => HistoryMode::Full,
    }
}

/// Formatting offered by a channel's button: the other setting
/// (F199).
pub(crate) fn other_formatting(current: ChannelFormatting) -> ChannelFormatting {
    match current {
        ChannelFormatting::Enabled => ChannelFormatting::Disabled,
        ChannelFormatting::Disabled => ChannelFormatting::Enabled,
    }
}

/// Access offered by a channel's button: the other setting (F73).
pub(crate) fn other_audience(current: ChannelAudience) -> ChannelAudience {
    match current {
        ChannelAudience::Everyone => ChannelAudience::Admins,
        ChannelAudience::Admins => ChannelAudience::Everyone,
    }
}

/// Share right offered by the button of a voice channel: the next
/// setting, "everyone" after "nobody" (F119).
pub(crate) fn next_share(current: SharePolicy) -> SharePolicy {
    match current {
        SharePolicy::Everyone => SharePolicy::Admins,
        SharePolicy::Admins => SharePolicy::Nobody,
        SharePolicy::Nobody => SharePolicy::Everyone,
    }
}

/// Duration of the chosen ban (F41).
pub(crate) fn ban_duration(choice: BanChoice, custom: &str) -> Result<BanDuration, AdminLabel> {
    let seconds = match choice {
        BanChoice::Permanent => return Ok(BanDuration::Permanent),
        BanChoice::Hour => 3_600,
        BanChoice::Day => 86_400,
        BanChoice::Week => 7 * 86_400,
        BanChoice::Month => 30 * 86_400,
        BanChoice::Custom => parse_duration(custom)?,
    };
    BanSeconds::new(seconds)
        .map(|seconds| BanDuration::Temporary { seconds })
        .map_err(|_| AdminLabel::DurationTooLong)
}

/// Duration typed: a number followed by `m` (minutes), `h` (hours), `j` or `d`
/// (days), for example "45m", "2h", "3j" or "3d".
pub(crate) fn parse_duration(text: &str) -> Result<u64, AdminLabel> {
    let invalid = || AdminLabel::DurationInvalid;
    let text = text.trim().to_lowercase();
    let unit = text.chars().last().ok_or_else(invalid)?;
    let factor = match unit {
        'm' => 60,
        'h' => 3_600,
        'j' | 'd' => 86_400,
        _ => return Err(invalid()),
    };
    let count: u64 = text[..text.len() - unit.len_utf8()]
        .trim()
        .parse()
        .map_err(|_| invalid())?;
    match count.checked_mul(factor) {
        Some(0) | None => Err(invalid()),
        Some(seconds) => Ok(seconds),
    }
}

/// New position of an element of index `index` among `count` neighbors;
/// `None` at the limit.
pub(crate) fn moved(index: usize, count: usize, step: Step) -> Option<Position> {
    let target = match step {
        Step::Down => index.checked_sub(1)?,
        Step::Up => index + 1,
    };
    if target >= count {
        return None;
    }
    u32::try_from(target).ok().map(Position)
}

/// Next category of a channel: the first after its own, then none,
/// then the first.
pub(crate) fn next_category(
    current: Option<CategoryId>,
    categories: &[CategoryInfo],
) -> Option<CategoryId> {
    match current {
        None => categories.first().map(|category| category.id),
        Some(current) => categories
            .iter()
            .skip_while(|category| category.id != current)
            .nth(1)
            .map(|category| category.id),
    }
}

#[cfg(test)]
mod tests;
