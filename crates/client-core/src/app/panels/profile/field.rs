//! The fields of the "Profile" tab, and the actions the tab takes.

use super::super::super::intent::{DirectIntent, Field, Intent};

/// A field of the "Profile" tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileField {
    /// Path of the identity file.
    IdentityPath,
    /// My nickname on the shown server.
    Nickname,
    /// My tagline.
    Tagline,
    /// The link being typed.
    Link,
}

impl ProfileField {
    /// The field of the tab that `field` is, if any.
    pub(crate) fn of(field: Field) -> Option<Self> {
        match field {
            Field::IdentityPath => Some(Self::IdentityPath),
            Field::ProfileNickname => Some(Self::Nickname),
            Field::ProfileTagline => Some(Self::Tagline),
            Field::ProfileLink => Some(Self::Link),
            Field::MemberQuery
            | Field::GroupName
            | Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::Composer
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::Rename
            | Field::ServerName
            | Field::ServerPassword
            | Field::BanDuration
            | Field::FolderName
            | Field::EmojiSearch
            | Field::Search
            | Field::GifName
            | Field::StorageMaxFile
            | Field::StorageTotalQuota
            | Field::StorageMemberQuota
            | Field::StorageAlertPercent
            | Field::CleanupDays
            | Field::CleanupDirectDays
            | Field::MemberNickname
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain => None,
        }
    }
}

/// Actions of the "Profile" tab.
pub(crate) fn profile_accepts(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::Edit(
            Field::IdentityPath
                | Field::ProfileNickname
                | Field::ProfileTagline
                | Field::ProfileLink,
            _
        ) | Intent::Submit(
            Field::IdentityPath
                | Field::ProfileNickname
                | Field::ProfileTagline
                | Field::ProfileLink
        ) | Intent::PathChosen(_)
            | Intent::ExportIdentity
            | Intent::ImportIdentity
            | Intent::ConfirmImport
            | Intent::Profile(_)
            | Intent::Direct(DirectIntent::Unblock(..))
    )
}
