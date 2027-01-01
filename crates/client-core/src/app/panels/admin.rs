//! Admin menu (F40): what its tabs share, and its state; each tab keeps its
//! own in its module. The requests are built by the model; the server
//! remains the sole judge.

mod asking;
mod channels;
mod gifs;
mod members;
mod question;
mod roles;
mod scope_settings;
mod see_as;
mod server;

pub(crate) use channels::ChannelsPanel;
pub(crate) use gifs::GifsPanel;
pub(crate) use members::{
    BanDraft, MembersPanel, ROLE_SELECT, ban_duration, give_role, role_select,
};
pub(crate) use question::Question;
pub(crate) use roles::RolesPanel;
pub(crate) use scope_settings::ScopePanel;
pub(crate) use see_as::SeeAs;
pub(crate) use server::ServerPanel;

use disvoice_protocol::{SettingsScope, UserId};

use super::super::field_text::{FieldText, Revisions};
use super::super::focus::Form;
use super::super::intent::{AdminTab, Field, SelectId, SettingsPane};
use super::super::model::member_card::{CardStep, MemberCard};
use super::previews::PreviewsPanel;
use super::storage::StoragePanel;
use crate::i18n::Translated;
use crate::servers::ServerId;

/// Administration page of a server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AdminPanel {
    pub(crate) server: ServerId,
    pub(crate) tab: AdminTab,
    /// "Channels" tab.
    pub(crate) channels: ChannelsPanel,
    /// "Roles" tab.
    pub(crate) roles: RolesPanel,
    /// "Members" tab.
    pub(crate) members: MembersPanel,
    /// "Server" tab.
    pub(crate) server_tab: ServerPanel,
    /// "GIF" tab.
    pub(crate) gifs: GifsPanel,
    /// Card of a member over the page (F587).
    pub(crate) card: Option<Box<MemberCard>>,
    /// Question over the page.
    pub(crate) question: Option<Box<Question>>,
    /// Those to ask after it, about other changes.
    pub(crate) later: Vec<Question>,
    /// « Voir comme », in place of the tab shown (F610).
    pub(crate) see_as: Option<SeeAs>,
    /// List of boxes unfolded in the settings shown.
    pub(crate) unfolded: Option<SelectId>,
    /// Last server refusal or input error, rendered in the displayed
    /// language.
    pub(crate) error: Option<Translated>,
    /// "Storage" tab and cleanups (F255 to F259).
    pub(crate) storage: StoragePanel,
    /// "Link previews" tab (F398, F399).
    pub(crate) previews: PreviewsPanel,
}

/// Fields of the admin menu.
pub(crate) fn owns(field: Field) -> bool {
    match field {
        Field::NewCategory
        | Field::NewChannel
        | Field::NewRole
        | Field::ServerPassword
        | Field::BanDuration
        | Field::GifQuery
        | Field::AdminMemberQuery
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
        | Field::ProfileNickname
        | Field::ProfileTagline
        | Field::ProfileLink => false,
    }
}

impl AdminPanel {
    /// The page, open on this tab.
    pub(crate) fn new(server: ServerId, tab: AdminTab, revisions: &mut Revisions) -> Self {
        Self {
            server,
            tab,
            channels: ChannelsPanel::new(revisions),
            roles: RolesPanel::new(revisions),
            members: MembersPanel::new(revisions),
            server_tab: ServerPanel::new(revisions),
            gifs: GifsPanel::new(revisions),
            card: None,
            question: None,
            later: Vec::new(),
            see_as: None,
            unfolded: None,
            error: None,
            storage: StoragePanel::new(revisions),
            previews: PreviewsPanel::new(revisions),
        }
    }

    /// Edited field of the menu, if it exists at the moment.
    pub(crate) fn field_mut(&mut self, field: Field) -> Option<&mut FieldText> {
        match field {
            Field::NewCategory | Field::NewChannel => self.channels.field_mut(field),
            Field::NewRole => Some(&mut self.roles.new_name),
            Field::ServerPassword => self.server_tab.field_mut(field),
            Field::BanDuration => self.members.ban.as_mut().map(|ban| &mut ban.custom),
            Field::GifQuery => Some(&mut self.gifs.search),
            Field::AdminMemberQuery => Some(&mut self.members.search),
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
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink => None,
        }
    }

    /// Escape closes one thing at a time (F578): the question over the page,
    /// « Voir comme », a field, what asks for a confirmation, the choice of a ban, the card,
    /// the deletion shown, the list unfolded, the settings of a channel or
    /// of a role;
    /// `false` if there was nothing (the page then closes).
    pub(crate) fn cancel(&mut self) -> bool {
        self.error = None;
        self.end_question().is_some()
            || self.see_as.take().is_some()
            || self.cancel_field()
            || self.cancel_pending()
            || self.cancel_ban()
            || self.card.take().is_some()
            || self.storage.drop_preview()
            || self.unfolded.take().is_some()
            || self.channels.settings.take().is_some()
            || self.roles.settings.take().is_some()
    }

    /// Closes the field open on the page.
    pub(crate) fn cancel_field(&mut self) -> bool {
        self.tab == AdminTab::Channels && self.channels.new_category.take().is_some()
    }

    fn cancel_pending(&mut self) -> bool {
        self.card_leaves(|step| matches!(step, CardStep::Link(_)))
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

    /// Form in front, for the keyboard (F71): that of the tab, none under what
    /// is over the page nor while « Voir comme » is in its place.
    pub(crate) fn form(&self) -> Option<Form> {
        if !self.tab_in_sight() {
            return None;
        }
        Some(match self.tab {
            AdminTab::Channels => self.channels.form(),
            AdminTab::Roles => Form::AdminRoles,
            AdminTab::Members => self.members.form(),
            AdminTab::Server => Form::AdminServer,
            AdminTab::Gifs => Form::AdminGifs,
            AdminTab::Storage => Form::AdminStorage(self.storage.total_quota_entry()),
            AdminTab::LinkPreviews => Form::AdminPreviews,
            AdminTab::Theme => Form::AdminTheme,
        })
    }

    /// Opens the settings of this place, or closes them: the list unfolded in
    /// those of another one folds.
    pub(crate) fn show_settings(&mut self, scope: Option<SettingsScope>) {
        let tab = &mut self.channels;
        if tab.settings.as_ref().map(ScopePanel::scope) != scope {
            self.unfolded = None;
            tab.settings = scope.map(ScopePanel::new);
        }
    }

    /// Shows this part of the settings: the list unfolded in the other folds.
    pub(crate) fn show_pane(&mut self, pane: SettingsPane) {
        if self.channels.pane != pane {
            self.unfolded = None;
        }
        self.channels.pane = pane;
    }

    /// Unfolds this list in place of the one that was, or folds it.
    pub(crate) fn fold(&mut self, list: SelectId) {
        self.unfolded = (self.unfolded.as_ref() != Some(&list)).then_some(list);
    }

    /// Prepares the ban of a user.
    pub(crate) fn start_ban(&mut self, user: UserId, revisions: &mut Revisions) {
        self.members.start_ban(user, revisions);
    }
}
