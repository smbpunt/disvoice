//! Keyboard navigation in forms (F71, F72): field order
//! of each form for Tab and Shift+Tab, field activated on opening and
//! Enter action in each field. The active field sends its name with
//! Tab: the model does not know where the user clicked.

use super::intent::{
    AdminChannelIntent, AdminIntent, AdminMemberIntent, AdminServerIntent, CleanupChoice,
    DirectIntent, DomainList, Field, GifIntent, Intent, LinkPreviewIntent, MemberCardIntent,
    ProfileIntent, ReactIntent, SearchIntent, StorageIntent,
};

/// Form displayed, as the keyboard walks through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// Adding a server (F01).
    AddServer,
    /// Password asked again.
    Password,
    /// First-start admin token (F42).
    AdminToken,
    /// "Profile" tab of the settings page (F63, F304).
    Profile(ProfileEntry),
    /// Administration, "Channels" tab.
    AdminChannels(Renaming),
    /// Administration, "Members" tab.
    AdminMembers(BanEntry),
    /// Administration, "Server" tab.
    AdminServer,
    /// Administration, "Storage" tab (F256, F259, F267, F271).
    AdminStorage(TotalQuotaEntry),
    /// Card of a member: nickname given by an admin (F283).
    MemberNickname,
    /// The name changed in place by its pencil (F568).
    InlineEdit,
    /// Administration, "GIF" tab (F251).
    AdminGifs(GifRenaming),
    /// Member picker: the search (F321).
    MemberPicker,
    /// Administration, "Link previews" tab (F398).
    AdminPreviews,
    /// Administration, "Theme" tab: nothing to type (F506).
    AdminTheme,
}

/// Fields of the "Profile" tab: those of the server shown and of the parts
/// it enables (F305), then the identity path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProfileEntry {
    /// No server connected, or my profile not read on it: the identity
    /// path alone.
    IdentityOnly,
    /// Nickname, tagline and link.
    Full,
    /// Taglines disabled.
    NoTagline,
    /// Links disabled.
    NoLinks,
    /// Taglines and links disabled.
    NicknameOnly,
}

/// Rename of a GIF in the "GIF" tab: its field is shown or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GifRenaming {
    Hidden,
    Shown,
}

/// Total quota of the "Storage" tab: typed, or set by the environment of
/// the server and shown without a field (F271).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TotalQuotaEntry {
    Typed,
    Locked,
}

/// Rename in progress in the "Channels" tab: the field is displayed in
/// place of the name, in the list of categories or in that of channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Renaming {
    Nothing,
    Category,
    Channel,
}

/// Ban duration field being prepared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BanEntry {
    /// No ban in progress, or proposed duration chosen.
    Hidden,
    /// "Other duration" chosen: the field is displayed.
    Shown,
}

/// Direction of the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Tab.
    Next,
    /// Shift+Tab.
    Previous,
}

/// How the focus reached the active field.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FocusArrival {
    /// Placed by the application (form opened, picker shown), or Tab that
    /// stays in the only field of its form: the caret stays where the
    /// field has it.
    #[default]
    Placed,
    /// Tab or Shift+Tab came from another field (F71): the whole value is
    /// selected, as in a browser form (F276).
    Tab,
    /// A pencil opened the field on a name to replace: the whole name is
    /// selected (F568).
    Opened,
}

/// Field where Tab led, in which form, and number of the move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusMove {
    pub(crate) form: Form,
    pub(crate) field: Field,
    pub(crate) revision: u64,
    pub(crate) arrival: FocusArrival,
}

/// Fields of the form, in screen order.
pub(crate) fn fields(form: Form) -> &'static [Field] {
    match form {
        Form::AddServer => &[Field::Host, Field::Port, Field::Nickname, Field::Password],
        Form::Password => &[Field::PromptPassword],
        Form::AdminToken => &[Field::AdminToken],
        Form::Profile(entry) => profile_fields(entry),
        Form::AdminChannels(Renaming::Nothing) => &[Field::NewCategory, Field::NewChannel],
        Form::AdminChannels(Renaming::Category) => {
            &[Field::NewCategory, Field::Rename, Field::NewChannel]
        }
        Form::AdminChannels(Renaming::Channel) => {
            &[Field::NewCategory, Field::NewChannel, Field::Rename]
        }
        Form::AdminMembers(BanEntry::Hidden) => &[],
        Form::AdminMembers(BanEntry::Shown) => &[Field::BanDuration],
        Form::AdminServer => &[Field::ServerName, Field::ServerPassword],
        Form::AdminStorage(TotalQuotaEntry::Typed) => &[
            Field::StorageMaxFile,
            Field::StorageTotalQuota,
            Field::StorageMemberQuota,
            Field::StorageAlertPercent,
            Field::CleanupDays,
            Field::CleanupDirectDays,
        ],
        Form::AdminStorage(TotalQuotaEntry::Locked) => &[
            Field::StorageMaxFile,
            Field::StorageMemberQuota,
            Field::StorageAlertPercent,
            Field::CleanupDays,
            Field::CleanupDirectDays,
        ],
        Form::InlineEdit => &[Field::Rename],
        Form::MemberNickname => &[Field::MemberNickname],
        Form::MemberPicker => &[Field::MemberQuery],
        Form::AdminGifs(GifRenaming::Hidden) | Form::AdminTheme => &[],
        Form::AdminGifs(GifRenaming::Shown) => &[Field::GifName],
        Form::AdminPreviews => &[Field::PreviewAllowedDomain, Field::PreviewBlockedDomain],
    }
}

fn profile_fields(entry: ProfileEntry) -> &'static [Field] {
    use Field::{IdentityPath, ProfileLink, ProfileNickname, ProfileTagline};
    match entry {
        ProfileEntry::IdentityOnly => &[IdentityPath],
        ProfileEntry::Full => &[ProfileNickname, ProfileTagline, ProfileLink, IdentityPath],
        ProfileEntry::NoTagline => &[ProfileNickname, ProfileLink, IdentityPath],
        ProfileEntry::NoLinks => &[ProfileNickname, ProfileTagline, IdentityPath],
        ProfileEntry::NicknameOnly => &[ProfileNickname, IdentityPath],
    }
}

/// Field activated when the form is displayed. Administration
/// activates one only for the input just opened (rename, duration).
pub(crate) fn initial(form: Form) -> Option<Field> {
    match form {
        Form::AddServer
        | Form::Password
        | Form::AdminToken
        | Form::InlineEdit
        | Form::MemberNickname
        | Form::MemberPicker => fields(form).first().copied(),
        Form::AdminChannels(Renaming::Category | Renaming::Channel) => Some(Field::Rename),
        Form::AdminMembers(BanEntry::Shown) => Some(Field::BanDuration),
        Form::AdminGifs(GifRenaming::Shown) => Some(Field::GifName),
        Form::AdminGifs(GifRenaming::Hidden)
        | Form::AdminChannels(Renaming::Nothing)
        | Form::AdminMembers(BanEntry::Hidden)
        | Form::AdminServer
        | Form::AdminStorage(_)
        | Form::AdminPreviews
        | Form::AdminTheme
        | Form::Profile(_) => None,
    }
}

/// Next or previous field from `from`, wrapping around; from a field
/// outside the form, the first (or the last) field.
pub(crate) fn step(form: Form, from: Field, direction: Direction) -> Option<Field> {
    let fields = fields(form);
    let count = fields.len();
    let index = match (fields.iter().position(|field| *field == from), direction) {
        (Some(index), Direction::Next) => (index + 1) % count,
        (Some(index), Direction::Previous) => (index + count - 1) % count,
        (None, Direction::Next) => 0,
        (None, Direction::Previous) => count.checked_sub(1)?,
    };
    fields.get(index).copied()
}

/// Active field of the form and number of its last move: the one
/// where Tab led if it still belongs to this form, otherwise the
/// opening field (number 0).
pub(crate) fn current(form: Form, moved: Option<FocusMove>) -> (Option<Field>, u64) {
    match moved {
        Some(moved) if moved.form == form && fields(form).contains(&moved.field) => {
            (Some(moved.field), moved.revision)
        }
        Some(_) | None => (initial(form), 0),
    }
}

/// Enter action in a field (F72); nothing in the identity path, where
/// the user chooses between export and import.
pub(crate) fn on_enter(field: Field) -> Option<Intent> {
    let admin = |action| Some(Intent::Admin(action));
    match field {
        Field::Host | Field::Port | Field::Nickname | Field::Password => {
            Some(Intent::ConfirmAddServer)
        }
        Field::PromptPassword => Some(Intent::ConfirmPassword),
        Field::Composer => Some(Intent::SendDraft),
        Field::IdentityPath => None,
        Field::AdminToken => Some(Intent::RedeemToken),
        Field::NewCategory => admin(AdminIntent::Channels(AdminChannelIntent::CreateCategory)),
        Field::NewChannel => admin(AdminIntent::Channels(AdminChannelIntent::CreateChannel)),
        // A name changed in place takes its Enter first (F568).
        Field::Rename => admin(AdminIntent::Channels(AdminChannelIntent::ConfirmRename)),
        Field::ServerName => admin(AdminIntent::Server(AdminServerIntent::RenameServer)),
        Field::ServerPassword => admin(AdminIntent::Server(AdminServerIntent::SetPassword)),
        Field::BanDuration => admin(AdminIntent::Members(AdminMemberIntent::ConfirmBan)),
        Field::EmojiSearch => Some(Intent::React(ReactIntent::PickFirst)),
        Field::Search => Some(Intent::Search(SearchIntent::Launch)),
        Field::GifName => Some(Intent::Gifs(GifIntent::ConfirmRename)),
        Field::StorageMaxFile
        | Field::StorageTotalQuota
        | Field::StorageMemberQuota
        | Field::StorageAlertPercent => Some(Intent::Storage(StorageIntent::SaveLimits)),
        Field::CleanupDays => Some(Intent::Storage(StorageIntent::Plan(
            CleanupChoice::OlderThan,
        ))),
        Field::CleanupDirectDays => Some(Intent::Storage(StorageIntent::Plan(
            CleanupChoice::DirectOlderThan,
        ))),
        Field::MemberNickname => Some(Intent::MemberCard(MemberCardIntent::ConfirmRename)),
        Field::MemberQuery => Some(Intent::Direct(DirectIntent::ConfirmPick)),
        Field::ProfileNickname => Some(Intent::Profile(ProfileIntent::SaveNickname)),
        Field::ProfileTagline => Some(Intent::Profile(ProfileIntent::SaveTagline)),
        Field::ProfileLink => Some(Intent::Profile(ProfileIntent::AddLink)),
        Field::PreviewAllowedDomain => Some(Intent::LinkPreview(LinkPreviewIntent::AddDomain(
            DomainList::Allowed,
        ))),
        Field::PreviewBlockedDomain => Some(Intent::LinkPreview(LinkPreviewIntent::AddDomain(
            DomainList::Blocked,
        ))),
    }
}

#[cfg(test)]
#[path = "focus_tests.rs"]
mod tests;
