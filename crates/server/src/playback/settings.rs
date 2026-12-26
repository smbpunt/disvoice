//! The settings of the music and videos for the whole server, section
//! `[playback]` of the file (migration 0026): on or off (F542), and the key
//! of the music program (F545).

use disvoice_protocol::{FeatureState, PublicKey};

use crate::storage::StoreError;

/// Settings of the music and videos.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct PlaybackSettings {
    /// Can music and videos be launched (F542)?
    pub(crate) state: FeatureState,
    /// Key of the only music program let in; `None`: videos only (F545).
    pub(crate) companion_key: Option<CompanionKey>,
}

/// Public key of the music program, one that a signature can be checked
/// against: a mistyped key is refused when it is declared, instead of
/// refusing the program later without saying why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CompanionKey(PublicKey);

/// These 32 bytes are not an Ed25519 public key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not an Ed25519 public key")]
pub(crate) struct NotAnEd25519Key;

impl CompanionKey {
    /// Accepts `key` if it is a point of the curve, and not one of the few
    /// weak ones, whose signatures prove nothing.
    pub(crate) fn new(key: PublicKey) -> Result<Self, NotAnEd25519Key> {
        match ed25519_dalek::VerifyingKey::from_bytes(key.as_bytes()) {
            Ok(point) if !point.is_weak() => Ok(Self(key)),
            Ok(_) | Err(_) => Err(NotAnEd25519Key),
        }
    }

    /// The key itself.
    pub(crate) fn get(self) -> PublicKey {
        self.0
    }
}

/// Writing of the settings: the switch by an admin from a client, both by
/// the configuration.
pub(crate) trait PlaybackSettingsWriter {
    /// Switches music and videos on or off; nothing stored is erased.
    fn set_playback_state(&mut self, state: FeatureState) -> Result<(), StoreError>;
    /// Declares the key of the music program, or removes it.
    fn set_companion_key(&mut self, key: Option<CompanionKey>) -> Result<(), StoreError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Public key of the first test vector of RFC 8032.
    const RFC_8032: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";

    /// F545: a real key is accepted; 32 bytes off the curve and the weak
    /// neutral point are not.
    #[test]
    fn only_a_key_that_signatures_are_checked_against_is_accepted() {
        let key = PublicKey::from_hex(RFC_8032).unwrap();
        assert_eq!(CompanionKey::new(key).map(CompanionKey::get), Ok(key));
        let mut off_curve = [0; 32];
        off_curve[0] = 2;
        let mut neutral = [0; 32];
        neutral[0] = 1;
        for bytes in [off_curve, neutral] {
            let refused = CompanionKey::new(PublicKey::from_bytes(bytes));
            assert_eq!(refused, Err(NotAnEd25519Key), "{bytes:?}");
        }
    }
}
