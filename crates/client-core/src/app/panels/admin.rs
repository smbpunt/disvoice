//! Admin menu (F40): what its tabs share, and its state; each tab keeps its
//! own in its module. The requests are built by the model; the server
//! remains the sole judge.

mod channels;
mod gifs;
mod members;
mod server;

pub(crate) use channels::{ChannelsPanel, moved};
pub(crate) use gifs::GifsPanel;
pub(crate) use members::{BanDraft, MembersPanel, ban_duration};
pub(crate) use server::ServerPanel;

use disvoice_protocol::{ChannelId, ServerName, UserId};

use super::super::field_text::{FieldText, Revisions};
use super::super::focus::Form;
use super::super::intent::{AdminTab, Field};
use super::super::model::member_card::{CardStep, MemberCard};
use super::previews::PreviewsPanel;
use super::storage::StoragePanel;
use crate::i18n::Translated;
use crate::servers::ServerId;

/// Destructive action awaiting its confirmation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pending {
    Kick(UserId),
}

/// Administration page of a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdminPanel {
    pub(crate) server: ServerId,
    pub(crate) tab: AdminTab,
    /// "Channels" tab.
    pub(crate) channels: ChannelsPanel,
    /// "Members" tab.
    pub(crate) members: MembersPanel,
    /// "Server" tab.
    pub(crate) server_tab: ServerPanel,
    /// "GIF" tab.
    pub(crate) gifs: GifsPanel,
    pub(crate) pending: Option<Pending>,
    /// Card of a member over the page (F587).
    pub(crate) card: Option<Box<MemberCard>>,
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
        | Field::PreviewBlockedDomain
        // The name of a row changed in place, by its pencil (F568).
        | Field::Rename => true,
        Field::MemberQuery
        | Field::Host
        | Field::Port
        | Field::Nickname
        | Field::Password
        | Field::PromptPassword
        | Field::Composer
        | Field::IdentityPath
        | Field::AdminToken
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
            channels: ChannelsPanel::new(revisions),
            members: MembersPanel::default(),
            server_tab: ServerPanel::new(name, revisions),
            gifs: GifsPanel::default(),
            pending: None,
            card: None,
            error: None,
            storage: StoragePanel::new(revisions),
            previews: PreviewsPanel::new(revisions),
        }
    }

    /// Edited field of the menu, if it exists at the moment.
    pub(crate) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        match field {
            Field::NewCategory | Field::NewChannel => self.channels.field_mut(field),
            Field::ServerName | Field::ServerPassword => self.server_tab.field_mut(field),
            Field::BanDuration => self.members.ban.as_mut().map(|ban| &mut ban.custom),
            Field::GifName => self.gifs.rename.as_mut().map(|(_, text)| text),
            Field::StorageMaxFile => Some(&mut self.storage.max_file),
            Field::StorageTotalQuota => Some(&mut self.storage.total_quota),
            Field::StorageMemberQuota => Some(&mut self.storage.member_quota),
            Field::StorageAlertPercent => Some(&mut self.storage.alert_percent),
            Field::CleanupDays => Some(&mut self.storage.days),
            Field::CleanupDirectDays => Some(&mut self.storage.direct_days),
            Field::PreviewAllowedDomain => Some(&mut self.previews.allowed),
            Field::PreviewBlockedDomain => Some(&mut self.previews.blocked),
            Field::Rename
            | Field::MemberQuery
            | Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::EmojiSearch
            | Field::Search
            | Field::MemberNickname
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink => None,
        }
    }

    /// Escape closes one thing at a time (F578): a field, what asks for a
    /// confirmation, the choice of a ban, the card, the deletion shown, the
    /// settings of a channel; `false` if there was nothing (the page then
    /// closes).
    pub(crate) fn cancel(&mut self) -> bool {
        self.error = None;
        self.cancel_field()
            || self.cancel_pending()
            || self.cancel_ban()
            || self.card.take().is_some()
            || self.storage.drop_preview()
            || self.channels.settings.take().is_some()
    }

    /// Closes the field open on the page.
    pub(crate) fn cancel_field(&mut self) -> bool {
        self.card_leaves(|step| matches!(step, CardStep::Rename(_)))
            || (self.tab == AdminTab::Channels && self.channels.new_category.take().is_some())
            || self.gifs.rename.take().is_some()
    }

    fn cancel_pending(&mut self) -> bool {
        let asks = |step: &CardStep| {
            matches!(
                step,
                CardStep::Link(_) | CardStep::Kick | CardStep::RemoveAvatar
            )
        };
        self.card_leaves(asks) || self.pending.take().is_some()
    }

    fn cancel_ban(&mut self) -> bool {
        self.card_leaves(|step| matches!(step, CardStep::Ban | CardStep::ConfirmBan(_)))
            || self.members.ban.take().is_some()
    }

    /// The card leaves its step, if it is one of those.
    fn card_leaves(&mut self, which: impl Fn(&CardStep) -> bool) -> bool {
        self.card
            .as_mut()
            .is_some_and(|card| which(&card.step) && card.cancel())
    }

    /// Another tab: what is in progress in this one closes, what is typed
    /// and a cleanup sent stay.
    pub(crate) fn leave_tab(&mut self) {
        let typed = self.channels.new_category.take();
        while self.cancel() {}
        self.channels.new_category = typed.filter(|name| !name.text().trim().is_empty());
    }

    /// Form in front, for the keyboard (F71): that of the card over the page,
    /// otherwise that of the tab.
    pub(crate) fn form(&self) -> Option<Form> {
        if let Some(card) = &self.card {
            return card.form();
        }
        Some(match self.tab {
            AdminTab::Channels => self.channels.form(),
            AdminTab::Members => self.members.form(),
            AdminTab::Server => Form::AdminServer,
            AdminTab::Gifs => self.gifs.form(),
            AdminTab::Storage => Form::AdminStorage(self.storage.total_quota_entry()),
            AdminTab::LinkPreviews => Form::AdminPreviews,
            AdminTab::Theme => Form::AdminTheme,
        })
    }

    /// Opens the settings of a channel, or closes them: what a shorter
    /// duration of another one would remove is no longer shown.
    pub(crate) fn show_settings(&mut self, channel: Option<ChannelId>) {
        if self.channels.settings != channel {
            self.storage.drop_retention_preview();
        }
        self.channels.settings = channel;
    }

    /// Prepares the ban of a user.
    pub(crate) fn start_ban(&mut self, user: UserId, revisions: &mut Revisions) {
        self.pending = None;
        self.members.start_ban(user, revisions);
    }
}
