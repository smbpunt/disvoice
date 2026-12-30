//! Displayed fields, as the interface finds them to synchronize the
//! widgets that edit them.

use super::super::intent::Field;
use super::{AdminView, AppView, FieldView, MainView, ModalView, TitleBarView};

impl AppView {
    /// Text of a displayed field, to synchronize the widget that edits it:
    /// the composer under any window, the window's fields, otherwise those
    /// of the page.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        if field == Field::Composer {
            let MainView::Server(server) = &self.main else {
                return None;
            };
            return server.chat().map(|chat| &chat.composer.draft);
        }
        // A name changed in place, wherever its row is (F568).
        if let (Field::Rename, Some(renaming)) = (field, &self.renaming) {
            return Some(&renaming.field);
        }
        match &self.modal {
            Some(modal) => modal_field(modal, field),
            None => self.page_field(field),
        }
    }

    /// Field of the page, with no window over it.
    fn page_field(&self, field: Field) -> Option<&FieldView> {
        match (field, &self.main) {
            (Field::EmojiSearch, MainView::Server(server)) => server
                .chat()
                .and_then(|chat| chat.picker.as_ref())
                .map(|picker| &picker.search),
            (Field::Search, MainView::Server(_)) => match &self.title_bar {
                TitleBarView::Search(bar) => Some(&bar.query),
                TitleBarView::Navigation(_) | TitleBarView::Blank => None,
            },
            (
                Field::MemberQuery
                | Field::Host
                | Field::Port
                | Field::Nickname
                | Field::Password
                | Field::PromptPassword
                | Field::Composer
                | Field::IdentityPath
                | Field::AdminToken
                | Field::NewCategory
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
                | Field::MemberNickname
                | Field::ProfileNickname
                | Field::ProfileTagline
                | Field::ProfileLink
                | Field::EmojiSearch
                | Field::Search
                | Field::PreviewAllowedDomain
                | Field::PreviewBlockedDomain,
                _,
            ) => None,
        }
    }
}

/// Field of the window shown.
fn modal_field(modal: &ModalView, field: Field) -> Option<&FieldView> {
    match (field, modal) {
        (Field::Host, ModalView::AddServer(form)) => Some(&form.host),
        (Field::Port, ModalView::AddServer(form)) => Some(&form.port),
        (Field::Nickname, ModalView::AddServer(form)) => Some(&form.nickname),
        (Field::Password, ModalView::AddServer(form)) => Some(&form.password),
        (Field::PromptPassword, ModalView::Password(prompt)) => Some(&prompt.password),
        (field, ModalView::Settings(settings)) => settings.field(field),
        (Field::AdminToken, ModalView::AdminToken(token)) => Some(&token.token),
        (Field::MemberNickname, ModalView::Admin(admin)) => {
            admin.card.as_ref().and_then(|card| card.nickname_field())
        }
        (field, ModalView::Admin(admin)) => admin_field(admin, field),
        (Field::MemberNickname, ModalView::MemberCard(card)) => card.nickname_field(),
        (Field::MemberQuery, ModalView::MemberPicker(picker)) => Some(&picker.query),
        (
            Field::MemberQuery
            | Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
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
            | Field::MemberNickname
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink
            | Field::EmojiSearch
            | Field::Search
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain,
            _,
        ) => None,
    }
}

/// Admin menu field.
fn admin_field(admin: &AdminView, field: Field) -> Option<&FieldView> {
    match field {
        Field::NewCategory => Some(&admin.channels.new_category),
        Field::NewChannel => Some(&admin.channels.new_channel),
        Field::Rename => admin.channels.rename.as_ref(),
        Field::ServerName => Some(&admin.server.name),
        Field::ServerPassword => Some(&admin.server.password),
        Field::BanDuration => admin
            .members
            .ban
            .as_ref()
            .and_then(|ban| ban.custom.as_ref()),
        Field::GifName => admin.gifs.as_ref().and_then(|gifs| gifs.rename.as_ref()),
        Field::StorageMaxFile
        | Field::StorageTotalQuota
        | Field::StorageMemberQuota
        | Field::StorageAlertPercent
        | Field::CleanupDays
        | Field::CleanupDirectDays => admin
            .storage
            .as_ref()
            .and_then(|storage| storage.field(field)),
        Field::PreviewAllowedDomain | Field::PreviewBlockedDomain => admin
            .link_previews
            .as_ref()
            .and_then(|previews| previews.field(field)),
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
        | Field::ProfileLink => None,
    }
}
