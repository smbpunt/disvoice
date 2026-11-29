//! Mentions d'un message, résolues par le serveur (F112, F114).

use serde::{Deserialize, Serialize};

use crate::constants::MAX_MENTIONS;
use crate::error::ValidationError;
use crate::types::ids::UserId;

/// Utilisateurs mentionnés : 0 à `MAX_MENTIONS`, sans doublon, par
/// identifiant croissant. En JSON : une liste d'entiers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<UserId>", into = "Vec<UserId>")]
pub struct MentionedUsers(Vec<UserId>);

impl MentionedUsers {
    /// Valide et construit la liste ; l'ordre reçu ne compte pas.
    pub fn new(mut users: Vec<UserId>) -> Result<Self, ValidationError> {
        if users.len() > MAX_MENTIONS {
            return Err(ValidationError::OutOfRange {
                field: "users",
                min: 0,
                max: MAX_MENTIONS as u64,
                actual: users.len() as u64,
            });
        }
        users.sort();
        let count = users.len();
        users.dedup();
        if users.len() != count {
            return Err(ValidationError::Duplicate { field: "users" });
        }
        Ok(Self(users))
    }

    /// Utilisateurs, par identifiant croissant.
    pub fn as_slice(&self) -> &[UserId] {
        &self.0
    }

    /// Cet utilisateur est-il dans la liste ?
    pub fn contains(&self, user: UserId) -> bool {
        self.0.binary_search(&user).is_ok()
    }
}

impl TryFrom<Vec<UserId>> for MentionedUsers {
    type Error = ValidationError;
    fn try_from(users: Vec<UserId>) -> Result<Self, Self::Error> {
        Self::new(users)
    }
}

impl From<MentionedUsers> for Vec<UserId> {
    fn from(users: MentionedUsers) -> Self {
        users.0
    }
}

/// Qui un message mentionne.
///
/// En JSON : `{"kind":"users","users":[3,7]}` ou `{"kind":"everyone"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MentionSet {
    /// Ces utilisateurs (`@pseudo`).
    Users {
        /// Utilisateurs mentionnés.
        users: MentionedUsers,
    },
    /// Tous ceux qui peuvent lire le canal (`@tous`, écrit par un admin).
    Everyone,
}

impl MentionSet {
    /// Aucune mention.
    pub fn none() -> Self {
        MentionSet::Users {
            users: MentionedUsers::default(),
        }
    }

    /// Le message mentionne-t-il cet utilisateur ? `@tous` mentionne tout
    /// le monde ; l'auteur ne se mentionne jamais, c'est à l'appelant de
    /// l'écarter.
    pub fn mentions(&self, user: UserId) -> bool {
        match self {
            MentionSet::Users { users } => users.contains(user),
            MentionSet::Everyone => true,
        }
    }
}

impl Default for MentionSet {
    fn default() -> Self {
        Self::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn user(id: u64) -> UserId {
        UserId::new(id).unwrap()
    }

    #[test]
    fn users_are_sorted_bounded_and_unique() {
        let users = MentionedUsers::new(vec![user(3), user(1)]).unwrap();
        assert_eq!(users.as_slice(), [user(1), user(3)]);
        assert!(MentionedUsers::new(vec![user(1), user(1)]).is_err());
        let too_many = (1..=MAX_MENTIONS as u64 + 1).map(user).collect();
        assert!(MentionedUsers::new(too_many).is_err());
        assert!(serde_json::from_str::<MentionedUsers>("[2,2]").is_err());
    }

    #[test]
    fn shapes() {
        let set = MentionSet::Users {
            users: MentionedUsers::new(vec![user(7), user(3)]).unwrap(),
        };
        assert_eq!(
            serde_json::to_string(&set).unwrap(),
            r#"{"kind":"users","users":[3,7]}"#
        );
        assert_eq!(
            serde_json::to_string(&MentionSet::Everyone).unwrap(),
            r#"{"kind":"everyone"}"#
        );
        assert!(set.mentions(user(3)));
        assert!(!set.mentions(user(4)));
        assert!(MentionSet::Everyone.mentions(user(4)));
        assert!(!MentionSet::none().mentions(user(1)));
    }
}
