//! One-time admin token of the first start (F42).

use disvoice_protocol::{AdminToken, Timestamp, UserId};

use crate::storage::StoreError;

/// Access to the pending admin token.
pub(crate) trait AdminTokenStore {
    /// Token still valid, if one remains.
    fn pending_admin_token(&self) -> Result<Option<AdminToken>, StoreError>;
    /// Invalidates the token and adds the key of `user` to the admins, in one
    /// go.
    fn consume_admin_token(&mut self, user: UserId, now: Timestamp) -> Result<(), StoreError>;
}

/// Failure to enter the token.
#[derive(Debug, thiserror::Error)]
pub(crate) enum RedeemError {
    /// Wrong token, or already used.
    #[error("invalid admin token")]
    Invalid,
    /// Storage error.
    #[error(transparent)]
    Store(#[from] StoreError),
}

/// Compares two tokens in constant time.
pub(crate) fn token_matches(pending: Option<&AdminToken>, given: &AdminToken) -> bool {
    pending.is_some_and(|pending| {
        let difference = pending
            .as_bytes()
            .iter()
            .zip(given.as_bytes())
            .fold(0u8, |acc, (a, b)| acc | (a ^ b));
        difference == 0
    })
}

/// The first to enter the right token becomes admin; the token is then
/// invalidated. To be run in one go on the database thread.
pub(crate) fn redeem<S: AdminTokenStore>(
    store: &mut S,
    user: UserId,
    given: &AdminToken,
    now: Timestamp,
) -> Result<(), RedeemError> {
    let pending = store.pending_admin_token()?;
    if !token_matches(pending.as_ref(), given) {
        return Err(RedeemError::Invalid);
    }
    store.consume_admin_token(user, now)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::login::{LoginRequest, login};
    use crate::storage::memory::MemoryStore;
    use disvoice_protocol::{Nickname, PublicKey, Role};

    fn member(store: &mut MemoryStore, key: u8, nickname: &str) -> UserId {
        let request = LoginRequest {
            public_key: PublicKey::from_bytes([key; 32]),
            nickname: Nickname::new(nickname).unwrap(),
            now: Timestamp(0),
        };
        login(store, &request).unwrap().user_id
    }

    #[test]
    fn first_redeemer_becomes_admin_then_token_is_spent() {
        let token = AdminToken::from_bytes([4; 16]);
        let mut store = MemoryStore::with_admin_token(token);
        let alice = member(&mut store, 1, "alice");
        let bob = member(&mut store, 2, "bob");
        redeem(&mut store, alice, &token, Timestamp(0)).unwrap();
        assert_eq!(store.role_of(alice), Some(Role::Admin));
        assert!(matches!(
            redeem(&mut store, bob, &token, Timestamp(0)),
            Err(RedeemError::Invalid)
        ));
        assert_eq!(store.role_of(bob), Some(Role::Member));
    }

    #[test]
    fn wrong_token_is_refused() {
        let mut store = MemoryStore::with_admin_token(AdminToken::from_bytes([4; 16]));
        let alice = member(&mut store, 1, "alice");
        let wrong = AdminToken::from_bytes([5; 16]);
        assert!(matches!(
            redeem(&mut store, alice, &wrong, Timestamp(0)),
            Err(RedeemError::Invalid)
        ));
        assert_eq!(store.role_of(alice), Some(Role::Member));
    }

    #[test]
    fn matching_requires_pending_token() {
        let token = AdminToken::from_bytes([4; 16]);
        assert!(token_matches(Some(&token), &token));
        assert!(!token_matches(None, &token));
    }
}
