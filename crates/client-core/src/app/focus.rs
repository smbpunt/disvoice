//! Keyboard navigation in forms (F71, F72): field order
//! of each form for Tab and Shift+Tab, field activated on opening and
//! Enter action in each field. The active field sends its name with
//! Tab: the model does not know where the user clicked.

use super::intent::{
    AdminIntent, CleanupChoice, Field, GifIntent, Intent, LibraryIntent, ReactIntent, SearchIntent,
    StorageIntent,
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
    /// "Identity" tab of the settings page (F63).
    Identity,
    /// Administration, onglet « Canaux ».
    AdminChannels(Renaming),
    /// Administration, onglet « Membres ».
    AdminMembers(BanEntry),
    /// Administration, onglet « Serveur ».
    AdminServer,
    /// Administration, "Storage" tab (F256, F259, F267, F271).
    AdminStorage(TotalQuotaEntry),
    /// "Your servers": name of a folder being renamed (F176).
    FolderName,
    /// Administration, "GIF" tab (F251).
    AdminGifs(GifRenaming),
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
    /// Maj+Tab.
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
        Form::Identity => &[Field::IdentityPath],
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
        ],
        Form::AdminStorage(TotalQuotaEntry::Locked) => &[
            Field::StorageMaxFile,
            Field::StorageMemberQuota,
            Field::StorageAlertPercent,
            Field::CleanupDays,
        ],
        Form::FolderName => &[Field::FolderName],
        Form::AdminGifs(GifRenaming::Hidden) => &[],
        Form::AdminGifs(GifRenaming::Shown) => &[Field::GifName],
    }
}

/// Field activated when the form is displayed. Administration
/// activates one only for the input just opened (rename, duration).
pub(crate) fn initial(form: Form) -> Option<Field> {
    match form {
        Form::AddServer | Form::Password | Form::AdminToken | Form::Identity | Form::FolderName => {
            fields(form).first().copied()
        }
        Form::AdminChannels(Renaming::Category | Renaming::Channel) => Some(Field::Rename),
        Form::AdminMembers(BanEntry::Shown) => Some(Field::BanDuration),
        Form::AdminGifs(GifRenaming::Shown) => Some(Field::GifName),
        Form::AdminGifs(GifRenaming::Hidden)
        | Form::AdminChannels(Renaming::Nothing)
        | Form::AdminMembers(BanEntry::Hidden)
        | Form::AdminServer
        | Form::AdminStorage(_) => None,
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

/// Enter action in a field (F72); nothing in the "Identity" tab,
/// where the user chooses between export and import.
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
        Field::NewCategory => admin(AdminIntent::CreateCategory),
        Field::NewChannel => admin(AdminIntent::CreateChannel),
        Field::Rename => admin(AdminIntent::ConfirmRename),
        Field::ServerName => admin(AdminIntent::RenameServer),
        Field::ServerPassword => admin(AdminIntent::SetPassword),
        Field::BanDuration => admin(AdminIntent::ConfirmBan),
        Field::FolderName => Some(Intent::Library(LibraryIntent::ConfirmRename)),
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// All the forms, in each of their states.
    const FORMS: [Form; 15] = [
        Form::FolderName,
        Form::AddServer,
        Form::Password,
        Form::AdminToken,
        Form::Identity,
        Form::AdminChannels(Renaming::Nothing),
        Form::AdminChannels(Renaming::Category),
        Form::AdminChannels(Renaming::Channel),
        Form::AdminMembers(BanEntry::Hidden),
        Form::AdminMembers(BanEntry::Shown),
        Form::AdminServer,
        Form::AdminGifs(GifRenaming::Hidden),
        Form::AdminGifs(GifRenaming::Shown),
        Form::AdminStorage(TotalQuotaEntry::Typed),
        Form::AdminStorage(TotalQuotaEntry::Locked),
    ];

    /// Fields visited by Tab (or Shift+Tab) from the first, one lap plus
    /// one field.
    fn tour(form: Form, direction: Direction) -> Vec<Field> {
        let fields = fields(form);
        let mut visited = Vec::new();
        let mut field = fields[0];
        for _ in 0..=fields.len() {
            field = step(form, field, direction).unwrap();
            visited.push(field);
        }
        visited
    }

    /// F71: Tab order in the add form, back to the first.
    #[test]
    fn tab_walks_the_add_server_form_and_wraps() {
        use Field::{Host, Nickname, Password, Port};
        assert_eq!(
            tour(Form::AddServer, Direction::Next),
            [Port, Nickname, Password, Host, Port]
        );
        assert_eq!(
            tour(Form::AddServer, Direction::Previous),
            [Password, Nickname, Port, Host, Password]
        );
    }

    /// F71: screen order in each admin tab.
    #[test]
    fn tab_follows_the_screen_order_in_administration() {
        use Field::{BanDuration, NewCategory, NewChannel, Rename, ServerName, ServerPassword};
        let next = |form| tour(form, Direction::Next);
        assert_eq!(
            next(Form::AdminChannels(Renaming::Nothing)),
            [NewChannel, NewCategory, NewChannel]
        );
        assert_eq!(
            next(Form::AdminChannels(Renaming::Category)),
            [Rename, NewChannel, NewCategory, Rename]
        );
        assert_eq!(
            next(Form::AdminChannels(Renaming::Channel)),
            [NewChannel, Rename, NewCategory, NewChannel]
        );
        assert_eq!(
            next(Form::AdminServer),
            [ServerPassword, ServerName, ServerPassword]
        );
        assert_eq!(
            next(Form::AdminMembers(BanEntry::Shown)),
            [BanDuration, BanDuration]
        );
        assert_eq!(
            step(
                Form::AdminMembers(BanEntry::Hidden),
                BanDuration,
                Direction::Next
            ),
            None
        );
    }

    /// F71: a single field, Tab stays there; from a field foreign to the
    /// form, Tab goes to the first and Shift+Tab to the last.
    #[test]
    fn single_field_forms_and_foreign_fields() {
        for form in [
            Form::Password,
            Form::AdminToken,
            Form::Identity,
            Form::FolderName,
        ] {
            let only = fields(form)[0];
            assert_eq!(tour(form, Direction::Next), [only, only]);
        }
        assert_eq!(
            step(Form::AddServer, Field::Composer, Direction::Next),
            Some(Field::Host)
        );
        assert_eq!(
            step(Form::AddServer, Field::Composer, Direction::Previous),
            Some(Field::Password)
        );
    }

    /// The opening field is part of the form; a move
    /// is valid only in the form where it took place.
    #[test]
    fn moves_only_count_in_their_own_form() {
        for form in FORMS {
            if let Some(field) = initial(form) {
                assert!(fields(form).contains(&field), "{form:?}");
            }
        }
        let moved = FocusMove {
            form: Form::AddServer,
            field: Field::Nickname,
            revision: 7,
            arrival: FocusArrival::Tab,
        };
        assert_eq!(
            current(Form::AddServer, Some(moved)),
            (Some(Field::Nickname), 7)
        );
        assert_eq!(current(Form::AddServer, None), (Some(Field::Host), 0));
        assert_eq!(
            current(Form::Password, Some(moved)),
            (Some(Field::PromptPassword), 0)
        );
    }

    /// F72: Enter validates the form from each field, except the
    /// "Identity" tab (two possible actions).
    #[test]
    fn enter_submits_each_form() {
        let admin = |action| Some(Intent::Admin(action));
        let cases = [
            (Field::Host, Some(Intent::ConfirmAddServer)),
            (Field::Port, Some(Intent::ConfirmAddServer)),
            (Field::Nickname, Some(Intent::ConfirmAddServer)),
            (Field::Password, Some(Intent::ConfirmAddServer)),
            (Field::PromptPassword, Some(Intent::ConfirmPassword)),
            (Field::Composer, Some(Intent::SendDraft)),
            (Field::IdentityPath, None),
            (Field::AdminToken, Some(Intent::RedeemToken)),
            (Field::NewCategory, admin(AdminIntent::CreateCategory)),
            (Field::NewChannel, admin(AdminIntent::CreateChannel)),
            (Field::Rename, admin(AdminIntent::ConfirmRename)),
            (Field::ServerName, admin(AdminIntent::RenameServer)),
            (Field::ServerPassword, admin(AdminIntent::SetPassword)),
            (Field::BanDuration, admin(AdminIntent::ConfirmBan)),
            (
                Field::FolderName,
                Some(Intent::Library(LibraryIntent::ConfirmRename)),
            ),
            (
                Field::EmojiSearch,
                Some(Intent::React(ReactIntent::PickFirst)),
            ),
            (Field::Search, Some(Intent::Search(SearchIntent::Launch))),
            (Field::GifName, Some(Intent::Gifs(GifIntent::ConfirmRename))),
            (
                Field::StorageMaxFile,
                Some(Intent::Storage(StorageIntent::SaveLimits)),
            ),
            (
                Field::StorageTotalQuota,
                Some(Intent::Storage(StorageIntent::SaveLimits)),
            ),
            (
                Field::StorageMemberQuota,
                Some(Intent::Storage(StorageIntent::SaveLimits)),
            ),
            (
                Field::StorageAlertPercent,
                Some(Intent::Storage(StorageIntent::SaveLimits)),
            ),
            (
                Field::CleanupDays,
                Some(Intent::Storage(StorageIntent::Plan(
                    CleanupChoice::OlderThan,
                ))),
            ),
        ];
        assert_eq!(cases.len(), Field::ALL.len());
        for (field, intent) in cases {
            assert_eq!(on_enter(field), intent, "{field:?}");
        }
    }
}
