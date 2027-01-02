//! Mentions of a message, resolved by the server (F112, F114).

use serde::{Deserialize, Serialize};

use crate::constants::MAX_MENTIONS;
use crate::error::ValidationError;
use crate::types::ids::UserId;

/// Mentioned users: 0 to `MAX_MENTIONS`, without duplicates, by ascending
/// identifier. In JSON: a list of integers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<UserId>", into = "Vec<UserId>")]
pub struct MentionedUsers(Vec<UserId>);

impl MentionedUsers {
    /// Validates and builds the list; the received order does not matter.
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

    /// Users, by ascending identifier.
    pub fn as_slice(&self) -> &[UserId] {
        &self.0
    }

    /// Is this user in the list?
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

/// Whom a message mentions.
///
/// In JSON: `{"kind":"users","users":[3,7]}` or `{"kind":"everyone"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MentionSet {
    /// These users (`@nickname`).
    Users {
        /// Mentioned users.
        users: MentionedUsers,
    },
    /// Everyone who can read the channel (`@tous`, written by an admin).
    Everyone,
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl MentionSet {
    /// No mention.
    pub fn none() -> Self {
        MentionSet::Users {
            users: MentionedUsers::default(),
        }
    }

    /// Does the message mention this user? `@tous` mentions everyone; the
    /// author never mentions themselves, it is up to the caller to rule
    /// them out.
    pub fn mentions(&self, user: UserId) -> bool {
        match self {
            MentionSet::Users { users } => users.contains(user),
            MentionSet::Everyone => true,
            MentionSet::Unknown => false,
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
