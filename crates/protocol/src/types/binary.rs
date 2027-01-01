//! Fixed-size binary values, encoded as lowercase hexadecimal in JSON.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::constants::{ADMIN_TOKEN_BYTES, CHALLENGE_BYTES, THEME_ID_BYTES};
use crate::error::ValidationError;

/// Ed25519 public key of an identity (32 bytes, 64 hex characters).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PublicKey(#[serde(with = "hex_array")] [u8; 32]);

/// Ed25519 signature (64 bytes, 128 hex characters).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature(#[serde(with = "hex_array")] [u8; 64]);

/// Random challenge sent by the server (32 bytes, 64 hex characters).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge(#[serde(with = "hex_array")] [u8; CHALLENGE_BYTES]);

/// Single-use admin token of the first start (16 bytes, 32 hex characters, F42).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminToken(#[serde(with = "hex_array")] [u8; ADMIN_TOKEN_BYTES]);

/// Configuration revision: SHA-256 of the canonical form of the
/// configurable state (32 bytes, 64 hex characters).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConfigRevision(#[serde(with = "hex_array")] [u8; 32]);

/// Identifier of what a change would do (F596, F609, F614): SHA-256 of the
/// channels it touches, of who sees them and of how long they are kept, before
/// and after (32 bytes, 64 hex characters). Another effect has another one.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ImpactId(#[serde(with = "hex_array")] [u8; 32]);

/// Identifier of a server theme (16 random bytes, 32 hex characters): new at
/// every import, even of the same file, so a copy kept under it never goes
/// stale.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ThemeId(#[serde(with = "hex_array")] [u8; THEME_ID_BYTES]);

impl ThemeId {
    /// Builds the identifier from its raw bytes.
    pub fn from_bytes(bytes: [u8; THEME_ID_BYTES]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the identifier.
    pub fn as_bytes(&self) -> &[u8; THEME_ID_BYTES] {
        &self.0
    }

    /// Reads the identifier from 32 hexadecimal characters.
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text, "theme_id").map(Self)
    }

    /// Lowercase hexadecimal representation.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Debug for ThemeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ThemeId({})", self.to_hex())
    }
}

impl fmt::Display for ThemeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl ImpactId {
    /// Builds the identifier from its raw bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Reads the identifier from 64 hexadecimal characters.
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text, "impact_id").map(Self)
    }

    /// Lowercase hexadecimal representation.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Debug for ImpactId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ImpactId({})", self.to_hex())
    }
}

impl ConfigRevision {
    /// Builds the revision from its raw bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the revision.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Reads the revision from 64 hexadecimal characters.
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text, "revision").map(Self)
    }

    /// Lowercase hexadecimal representation.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl fmt::Debug for ConfigRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ConfigRevision({})", self.to_hex())
    }
}

impl fmt::Display for ConfigRevision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl PublicKey {
    /// Builds the key from its raw bytes.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the key.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Reads the key from 64 hexadecimal characters.
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text, "public_key").map(Self)
    }

    /// Lowercase hexadecimal representation.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl Signature {
    /// Builds the signature from its raw bytes.
    pub fn from_bytes(bytes: [u8; 64]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the signature.
    pub fn as_bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

impl Challenge {
    /// Builds the challenge from its raw bytes.
    pub fn from_bytes(bytes: [u8; CHALLENGE_BYTES]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the challenge.
    pub fn as_bytes(&self) -> &[u8; CHALLENGE_BYTES] {
        &self.0
    }
}

impl AdminToken {
    /// Builds the token from its raw bytes.
    pub fn from_bytes(bytes: [u8; ADMIN_TOKEN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the token.
    pub fn as_bytes(&self) -> &[u8; ADMIN_TOKEN_BYTES] {
        &self.0
    }

    /// Reads the token from 32 hexadecimal characters (as displayed in the logs).
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text.trim(), "admin_token").map(Self)
    }

    /// Lowercase hexadecimal representation, to display in the logs.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

fn decode_hex<const N: usize>(text: &str, field: &'static str) -> Result<[u8; N], ValidationError> {
    let mut bytes = [0u8; N];
    hex::decode_to_slice(text, &mut bytes).map_err(|_| ValidationError::InvalidHex {
        field,
        expected_bytes: N,
    })?;
    Ok(bytes)
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", self.to_hex())
    }
}

impl fmt::Display for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Signature({})", hex::encode(self.0))
    }
}

impl fmt::Debug for Challenge {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Challenge({})", hex::encode(self.0))
    }
}

impl fmt::Debug for AdminToken {
    /// The token is a secret: it does not appear in debug traces.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AdminToken(…)")
    }
}

/// Serialization of a fixed-size byte array as a hexadecimal string.
mod hex_array {
    use serde::{Deserialize, Deserializer, Serializer};

    pub(super) fn serialize<S: Serializer, const N: usize>(
        bytes: &[u8; N],
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&hex::encode(bytes))
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>, const N: usize>(
        deserializer: D,
    ) -> Result<[u8; N], D::Error> {
        let text = String::deserialize(deserializer)?;
        super::decode_hex(&text, "hex").map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn public_key_round_trips_as_hex() {
        let key = PublicKey::from_bytes([0xab; 32]);
        let json = serde_json::to_string(&key).unwrap();
        assert_eq!(json, format!("\"{}\"", "ab".repeat(32)));
        assert_eq!(serde_json::from_str::<PublicKey>(&json).unwrap(), key);
    }

    #[test]
    fn wrong_length_is_rejected() {
        assert!(serde_json::from_str::<PublicKey>("\"abcd\"").is_err());
        assert!(serde_json::from_str::<Signature>(&format!("\"{}\"", "00".repeat(32))).is_err());
        assert!(AdminToken::from_hex("zz").is_err());
    }

    #[test]
    fn admin_token_accepts_surrounding_spaces() {
        let token = AdminToken::from_bytes([1; 16]);
        let parsed = AdminToken::from_hex(&format!("  {}\n", token.to_hex())).unwrap();
        assert_eq!(parsed, token);
    }

    #[test]
    fn admin_token_debug_hides_secret() {
        let token = AdminToken::from_bytes([0xcd; 16]);
        assert!(!format!("{token:?}").contains("cd"));
    }
}
