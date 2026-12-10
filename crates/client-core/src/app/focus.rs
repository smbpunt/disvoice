//! Navigation au clavier dans les formulaires (F71, F72) : ordre des champs
//! de chaque formulaire pour Tab et Maj+Tab, champ activé à l'ouverture et
//! action d'Entrée dans chaque champ. Le champ actif envoie son nom avec
//! Tab : le modèle ne sait pas où l'utilisateur a cliqué.

use super::intent::{AdminIntent, Field, Intent, LibraryIntent, ReactIntent, SearchIntent};

/// Formulaire affiché, tel que le clavier le parcourt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// Ajout d'un serveur (F01).
    AddServer,
    /// Mot de passe redemandé.
    Password,
    /// Jeton admin du premier démarrage (F42).
    AdminToken,
    /// Onglet « Identité » de la page de réglages (F63).
    Identity,
    /// Administration, onglet « Canaux ».
    AdminChannels(Renaming),
    /// Administration, onglet « Membres ».
    AdminMembers(BanEntry),
    /// Administration, onglet « Serveur ».
    AdminServer,
    /// « Vos serveurs » : nom d'un dossier en renommage (F176).
    FolderName,
}

/// Renommage en cours dans l'onglet « Canaux » : le champ s'affiche à la
/// place du nom, dans la liste des catégories ou dans celle des canaux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Renaming {
    Nothing,
    Category,
    Channel,
}

/// Champ de durée du bannissement en préparation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BanEntry {
    /// Pas de bannissement en cours, ou durée proposée choisie.
    Hidden,
    /// « Autre durée » choisie : le champ est affiché.
    Shown,
}

/// Sens du déplacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Direction {
    /// Tab.
    Next,
    /// Maj+Tab.
    Previous,
}

/// Champ où Tab a mené, dans quel formulaire, et numéro du déplacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct FocusMove {
    pub(crate) form: Form,
    pub(crate) field: Field,
    pub(crate) revision: u64,
}

/// Champs du formulaire, dans l'ordre de l'écran.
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
        Form::FolderName => &[Field::FolderName],
    }
}

/// Champ activé quand le formulaire s'affiche. L'administration n'en
/// active un que pour la saisie qu'on vient d'ouvrir (renommage, durée).
pub(crate) fn initial(form: Form) -> Option<Field> {
    match form {
        Form::AddServer | Form::Password | Form::AdminToken | Form::Identity | Form::FolderName => {
            fields(form).first().copied()
        }
        Form::AdminChannels(Renaming::Category | Renaming::Channel) => Some(Field::Rename),
        Form::AdminMembers(BanEntry::Shown) => Some(Field::BanDuration),
        Form::AdminChannels(Renaming::Nothing)
        | Form::AdminMembers(BanEntry::Hidden)
        | Form::AdminServer => None,
    }
}

/// Champ suivant ou précédent de `from`, en bouclant ; depuis un champ
/// hors du formulaire, le premier (ou le dernier) champ.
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

/// Champ actif du formulaire et numéro de son dernier déplacement : celui
/// où Tab a mené s'il appartient encore à ce formulaire, sinon le champ
/// d'ouverture (numéro 0).
pub(crate) fn current(form: Form, moved: Option<FocusMove>) -> (Option<Field>, u64) {
    match moved {
        Some(moved) if moved.form == form && fields(form).contains(&moved.field) => {
            (Some(moved.field), moved.revision)
        }
        Some(_) | None => (initial(form), 0),
    }
}

/// Action d'Entrée dans un champ (F72) ; rien dans l'onglet « Identité »,
/// où l'utilisateur choisit entre exporter et importer.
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tous les formulaires, dans chacun de leurs états.
    const FORMS: [Form; 11] = [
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
    ];

    /// Champs visités par Tab (ou Maj+Tab) depuis le premier, un tour plus
    /// un champ.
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

    /// F71 : ordre de Tab dans le formulaire d'ajout, retour au premier.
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

    /// F71 : ordre de l'écran dans chaque onglet d'administration.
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

    /// F71 : un seul champ, Tab y reste ; depuis un champ étranger au
    /// formulaire, Tab va au premier et Maj+Tab au dernier.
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

    /// Le champ d'ouverture fait partie du formulaire ; un déplacement ne
    /// vaut que dans le formulaire où il a eu lieu.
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

    /// F72 : Entrée valide le formulaire de chaque champ, sauf l'onglet
    /// « Identité » (deux actions possibles).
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
        ];
        assert_eq!(cases.len(), Field::ALL.len());
        for (field, intent) in cases {
            assert_eq!(on_enter(field), intent, "{field:?}");
        }
    }
}
