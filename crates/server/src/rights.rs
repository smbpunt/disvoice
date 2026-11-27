//! Vérification des droits : le seul endroit qui décide si un rôle peut
//! faire une action (tableau des rôles de la spec). Les droits sur les
//! messages d'autrui (modifier, supprimer) s'ajouteront ici avec le chat.

use disvoice_protocol::{ErrorCode, Role};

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
        Action::UseVoice | Action::Chat => true,
        Action::ManageChannels | Action::Moderate | Action::ManageRoles | Action::ManageServer => {
            role == Role::Admin
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    const EVERYONE: [Action; 2] = [Action::UseVoice, Action::Chat];
    const ADMIN_ONLY: [Action; 4] = [
        Action::ManageChannels,
        Action::Moderate,
        Action::ManageRoles,
        Action::ManageServer,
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
    fn denial_maps_to_forbidden() {
        let denied = authorize(Role::Member, Action::ManageServer).unwrap_err();
        assert_eq!(ErrorCode::from(denied), ErrorCode::Forbidden);
    }
}
