//! Tests of the keyboard navigation in forms (F71, F72).

use super::*;

/// All the forms, in each of their states.
const FORMS: [Form; 22] = [
    Form::InlineEdit,
    Form::MemberNickname,
    Form::AddServer,
    Form::Password,
    Form::AdminToken,
    Form::Profile(ProfileEntry::IdentityOnly),
    Form::Profile(ProfileEntry::Full),
    Form::Profile(ProfileEntry::NoTagline),
    Form::Profile(ProfileEntry::NoLinks),
    Form::Profile(ProfileEntry::NicknameOnly),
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
    Form::AdminPreviews,
    Form::AdminTheme,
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
        Form::Profile(ProfileEntry::IdentityOnly),
        Form::InlineEdit,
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
/// identity path (two possible actions).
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
        (
            Field::NewCategory,
            admin(AdminIntent::Channels(AdminChannelIntent::CreateCategory)),
        ),
        (
            Field::NewChannel,
            admin(AdminIntent::Channels(AdminChannelIntent::CreateChannel)),
        ),
        (
            Field::Rename,
            admin(AdminIntent::Channels(AdminChannelIntent::ConfirmRename)),
        ),
        (
            Field::ServerName,
            admin(AdminIntent::Server(AdminServerIntent::RenameServer)),
        ),
        (
            Field::ServerPassword,
            admin(AdminIntent::Server(AdminServerIntent::SetPassword)),
        ),
        (
            Field::BanDuration,
            admin(AdminIntent::Members(AdminMemberIntent::ConfirmBan)),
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
        (
            Field::CleanupDirectDays,
            Some(Intent::Storage(StorageIntent::Plan(
                CleanupChoice::DirectOlderThan,
            ))),
        ),
        (
            Field::ProfileNickname,
            Some(Intent::Profile(ProfileIntent::SaveNickname)),
        ),
        (
            Field::ProfileTagline,
            Some(Intent::Profile(ProfileIntent::SaveTagline)),
        ),
        (
            Field::ProfileLink,
            Some(Intent::Profile(ProfileIntent::AddLink)),
        ),
        (
            Field::MemberNickname,
            Some(Intent::MemberCard(MemberCardIntent::ConfirmRename)),
        ),
        (
            Field::MemberQuery,
            Some(Intent::Direct(DirectIntent::ConfirmPick)),
        ),
        (
            Field::PreviewAllowedDomain,
            Some(Intent::LinkPreview(LinkPreviewIntent::AddDomain(
                DomainList::Allowed,
            ))),
        ),
        (
            Field::PreviewBlockedDomain,
            Some(Intent::LinkPreview(LinkPreviewIntent::AddDomain(
                DomainList::Blocked,
            ))),
        ),
    ];
    assert_eq!(cases.len(), Field::ALL.len());
    for (field, intent) in cases {
        assert_eq!(on_enter(field), intent, "{field:?}");
    }
}
