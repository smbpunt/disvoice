//! Vérification des droits : le seul endroit qui décide si un rôle peut
//! faire une action (tableau des rôles de la spec), y compris sur les
//! messages selon qu'ils sont ceux de l'appelant ou d'un autre.

use disvoice_protocol::{ErrorCode, Role, UserId};

/// À qui appartient le message visé, du point de vue de l'appelant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ownership {
    /// Message de l'appelant.
    Own,
    /// Message d'un autre utilisateur.
    Others,
}

impl Ownership {
    /// Propriété d'un message écrit par `author`, vue par `caller`.
    pub(crate) fn of(caller: UserId, author: UserId) -> Self {
        if caller == author {
            Ownership::Own
        } else {
            Ownership::Others
        }
    }
}

/// Action soumise à autorisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// Rejoindre un canal vocal et y parler.
    UseVoice,
    /// Lire l'historique et écrire dans un canal.
    Chat,
    /// Créer, renommer, déplacer, supprimer canaux et catégories, régler leur débit.
    ManageChannels,
    /// Expulser ou bannir un utilisateur.
    Moderate,
    /// Promouvoir ou rétrograder un admin.
    ManageRoles,
    /// Changer le nom ou le mot de passe du serveur.
    ManageServer,
    /// Modifier un message (F33).
    EditMessage(Ownership),
    /// Supprimer un message (F33, F34).
    DeleteMessage(Ownership),
}

/// Action refusée pour ce rôle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("action {action:?} interdite au rôle {role:?}")]
pub(crate) struct Denied {
    /// Rôle de l'utilisateur.
    pub(crate) role: Role,
    /// Action refusée.
    pub(crate) action: Action,
}

impl From<Denied> for ErrorCode {
    fn from(_: Denied) -> Self {
        ErrorCode::Forbidden
    }
}

/// Le rôle `role` peut-il faire `action` ?
pub(crate) fn is_allowed(role: Role, action: Action) -> bool {
    match action {
        Action::UseVoice
        | Action::Chat
        | Action::EditMessage(Ownership::Own)
        | Action::DeleteMessage(Ownership::Own) => true,
        // Personne ne modifie le message d'un autre, pas même un admin.
        Action::EditMessage(Ownership::Others) => false,
        Action::ManageChannels
        | Action::Moderate
        | Action::ManageRoles
        | Action::ManageServer
        | Action::DeleteMessage(Ownership::Others) => role == Role::Admin,
    }
}

/// Autorise l'action ou renvoie le refus.
pub(crate) fn authorize(role: Role, action: Action) -> Result<(), Denied> {
    if is_allowed(role, action) {
        Ok(())
    } else {
        Err(Denied { role, action })
    }
}

/// Autorise une action sur un message écrit par `author`.
pub(crate) fn authorize_on_message(
    role: Role,
    caller: UserId,
    author: UserId,
    action: fn(Ownership) -> Action,
) -> Result<(), Denied> {
    authorize(role, action(Ownership::of(caller, author)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYONE: [Action; 4] = [
        Action::UseVoice,
        Action::Chat,
        Action::EditMessage(Ownership::Own),
        Action::DeleteMessage(Ownership::Own),
    ];
    const ADMIN_ONLY: [Action; 5] = [
        Action::ManageChannels,
        Action::Moderate,
        Action::ManageRoles,
        Action::ManageServer,
        Action::DeleteMessage(Ownership::Others),
    ];

    #[test]
    fn roles_table() {
        for action in EVERYONE {
            assert!(is_allowed(Role::Member, action), "{action:?}");
            assert!(is_allowed(Role::Admin, action), "{action:?}");
        }
        for action in ADMIN_ONLY {
            assert!(!is_allowed(Role::Member, action), "{action:?}");
            assert!(is_allowed(Role::Admin, action), "{action:?}");
        }
    }

    #[test]
    fn nobody_edits_the_message_of_another() {
        for role in [Role::Member, Role::Admin] {
            assert!(!is_allowed(role, Action::EditMessage(Ownership::Others)));
        }
    }

    #[test]
    fn message_rights_depend_on_the_author() {
        let alice = UserId::new(1).unwrap();
        let bob = UserId::new(2).unwrap();
        assert_eq!(Ownership::of(alice, alice), Ownership::Own);
        assert_eq!(Ownership::of(alice, bob), Ownership::Others);
        assert!(authorize_on_message(Role::Member, alice, alice, Action::EditMessage).is_ok());
        assert!(authorize_on_message(Role::Member, alice, bob, Action::EditMessage).is_err());
        assert!(authorize_on_message(Role::Member, alice, bob, Action::DeleteMessage).is_err());
        assert!(authorize_on_message(Role::Admin, alice, bob, Action::DeleteMessage).is_ok());
        assert!(authorize_on_message(Role::Admin, alice, bob, Action::EditMessage).is_err());
    }

    #[test]
    fn denial_maps_to_forbidden() {
        let denied = authorize(Role::Member, Action::ManageServer).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}
