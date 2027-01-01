//! Input fields of the application: limit, multi-line, mask.

use disvoice_protocol::{
    ADMIN_TOKEN_BYTES, MAX_MESSAGE_CHARS, MAX_NAME_CHARS, MAX_NICKNAME_CHARS, MAX_PASSWORD_CHARS,
    MAX_PREVIEW_HOST_CHARS, MAX_ROLE_NAME_CHARS, MAX_SEARCH_CHARS, MAX_TAGLINE_CHARS,
};

use super::super::TextField;

/// Input field of the application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Field {
    /// Add a server: host.
    Host,
    /// Add a server: port.
    Port,
    /// Add a server: nickname.
    Nickname,
    /// Add a server: server password, optional.
    Password,
    /// Password asked again for an already added server.
    PromptPassword,
    /// Message being written or edited.
    Composer,
    /// Path of the identity file to export or import (F03).
    IdentityPath,
    /// First-start admin token (F42).
    AdminToken,
    /// Administration: name of a new category.
    NewCategory,
    /// Administration: name of a new channel.
    NewChannel,
    /// Administration: name of a new role (F592).
    NewRole,
    /// Name changed in place by its pencil (F568); administration: new name
    /// of a category or a channel.
    Rename,
    /// Administration: new server password.
    ServerPassword,
    /// Administration: ban duration typed (e.g. "2h", "3j").
    BanDuration,
    /// Emoji picker search (F203).
    EmojiSearch,
    /// Chat header search bar (F220).
    Search,
    /// Administration: search in the GIF library (F588).
    GifQuery,
    /// Administration: search in the members (F584).
    AdminMemberQuery,
    /// Storage: maximum size of a file typed (F259).
    StorageMaxFile,
    /// Storage: total quota of the server typed, empty for none (F259).
    StorageTotalQuota,
    /// Storage: quota of each member typed, empty for none (F259).
    StorageMemberQuota,
    /// Storage: threshold of the alert typed, 1 to 100 % (F267).
    StorageAlertPercent,
    /// Storage: age in days of the files to remove (F256).
    CleanupDays,
    /// Storage: age in days of the direct messages to remove (F370).
    CleanupDirectDays,
    /// "Profile" tab: my nickname on the chosen server (F278).
    ProfileNickname,
    /// "Profile" tab: my tagline (F293).
    ProfileTagline,
    /// "Profile" tab: address or account name of a link (F294).
    ProfileLink,
    /// Member picker: nickname searched (F321).
    MemberQuery,
    /// Administration: domain to add to the allowed list of the link
    /// previews (F398).
    PreviewAllowedDomain,
    /// Administration: domain to add to the blocked list of the link
    /// previews (F398).
    PreviewBlockedDomain,
}

impl Field {
    /// All the fields.
    pub const ALL: [Field; 30] = [
        Field::Host,
        Field::Port,
        Field::Nickname,
        Field::Password,
        Field::PromptPassword,
        Field::Composer,
        Field::IdentityPath,
        Field::AdminToken,
        Field::NewCategory,
        Field::NewChannel,
        Field::NewRole,
        Field::Rename,
        Field::ServerPassword,
        Field::BanDuration,
        Field::EmojiSearch,
        Field::Search,
        Field::GifQuery,
        Field::AdminMemberQuery,
        Field::StorageMaxFile,
        Field::StorageTotalQuota,
        Field::StorageMemberQuota,
        Field::StorageAlertPercent,
        Field::CleanupDays,
        Field::CleanupDirectDays,
        Field::ProfileNickname,
        Field::ProfileTagline,
        Field::ProfileLink,
        Field::MemberQuery,
        Field::PreviewAllowedDomain,
        Field::PreviewBlockedDomain,
    ];

    /// Maximum number of characters that can be typed.
    pub fn max_chars(self) -> Option<usize> {
        match self {
            Field::Port => Some(5),
            Field::Password | Field::PromptPassword | Field::ServerPassword => {
                Some(MAX_PASSWORD_CHARS)
            }
            Field::Composer => Some(MAX_MESSAGE_CHARS),
            Field::AdminToken => Some(ADMIN_TOKEN_BYTES * 2),
            Field::NewCategory | Field::NewChannel | Field::Rename => Some(MAX_NAME_CHARS),
            Field::NewRole => Some(MAX_ROLE_NAME_CHARS),
            Field::BanDuration => Some(16),
            Field::EmojiSearch => Some(MAX_EMOJI_SEARCH_CHARS),
            Field::Search | Field::GifQuery => Some(MAX_SEARCH_CHARS),
            Field::StorageMaxFile | Field::StorageTotalQuota | Field::StorageMemberQuota => {
                Some(MAX_SIZE_CHARS)
            }
            Field::CleanupDays | Field::CleanupDirectDays => Some(5),
            Field::StorageAlertPercent => Some(5),
            Field::ProfileNickname => Some(MAX_NICKNAME_CHARS),
            Field::ProfileTagline => Some(MAX_TAGLINE_CHARS),
            Field::ProfileLink => Some(MAX_LINK_TYPED_CHARS),
            Field::MemberQuery | Field::AdminMemberQuery => {
                Some(disvoice_protocol::MAX_MEMBER_QUERY_CHARS)
            }
            // A host name, and the final dot that is removed.
            Field::PreviewAllowedDomain | Field::PreviewBlockedDomain => {
                Some(MAX_PREVIEW_HOST_CHARS + 1)
            }
            Field::Host | Field::Nickname | Field::IdentityPath => None,
        }
    }

    /// Does the field accept several lines (writing area, F197)?
    pub fn multiline(self) -> bool {
        match self {
            Field::Composer => true,
            Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Password
            | Field::PromptPassword
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::NewRole
            | Field::Rename
            | Field::ServerPassword
            | Field::BanDuration
            | Field::EmojiSearch
            | Field::Search
            | Field::GifQuery
            | Field::AdminMemberQuery
            | Field::StorageMaxFile
            | Field::StorageTotalQuota
            | Field::StorageMemberQuota
            | Field::StorageAlertPercent
            | Field::CleanupDays
            | Field::CleanupDirectDays
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink
            | Field::MemberQuery
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain => false,
        }
    }

    /// Empty content of this field, with its limit, lines and mask: the
    /// one the interface edits.
    pub fn empty_text(self) -> TextField {
        let field = if self.multiline() {
            TextField::multiline(self.max_chars())
        } else {
            TextField::new(self.max_chars())
        };
        if self.masked() {
            field.with_mask()
        } else {
            field
        }
    }

    /// Is the text masked on screen (password)?
    pub fn masked(self) -> bool {
        match self {
            Field::Password | Field::PromptPassword | Field::ServerPassword => true,
            Field::Host
            | Field::Port
            | Field::Nickname
            | Field::Composer
            | Field::IdentityPath
            | Field::AdminToken
            | Field::NewCategory
            | Field::NewChannel
            | Field::NewRole
            | Field::Rename
            | Field::BanDuration
            | Field::EmojiSearch
            | Field::Search
            | Field::GifQuery
            | Field::AdminMemberQuery
            | Field::StorageMaxFile
            | Field::StorageTotalQuota
            | Field::StorageMemberQuota
            | Field::StorageAlertPercent
            | Field::CleanupDays
            | Field::CleanupDirectDays
            | Field::ProfileNickname
            | Field::ProfileTagline
            | Field::ProfileLink
            | Field::MemberQuery
            | Field::PreviewAllowedDomain
            | Field::PreviewBlockedDomain => false,
        }
    }
}

/// Characters at most of a typed link: an address with its parameters,
/// which only the account name outlives (F294).
const MAX_LINK_TYPED_CHARS: usize = 200;

/// Characters at most of a size typed ("1,5 Go", "250 MB").
const MAX_SIZE_CHARS: usize = 16;

/// Characters at most of the emoji picker search: a GitHub short name
/// never has that many.
const MAX_EMOJI_SEARCH_CHARS: usize = 40;
