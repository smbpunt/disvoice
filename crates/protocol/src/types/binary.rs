//! Valeurs binaires de taille fixe, encodées en hexadécimal minuscule en JSON.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::constants::{ADMIN_TOKEN_BYTES, CHALLENGE_BYTES};
use crate::error::ValidationError;

/// Clé publique Ed25519 d'une identité (32 octets, 64 caractères hex).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PublicKey(#[serde(with = "hex_array")] [u8; 32]);

/// Signature Ed25519 (64 octets, 128 caractères hex).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signature(#[serde(with = "hex_array")] [u8; 64]);

/// Défi aléatoire envoyé par le serveur (32 octets, 64 caractères hex).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Challenge(#[serde(with = "hex_array")] [u8; CHALLENGE_BYTES]);

/// Jeton admin à usage unique du premier démarrage (16 octets, 32 caractères hex, F42).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AdminToken(#[serde(with = "hex_array")] [u8; ADMIN_TOKEN_BYTES]);

/// Révision de la configuration : SHA-256 de la forme canonique de l'état
/// configurable (32 octets, 64 caractères hex).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ConfigRevision(#[serde(with = "hex_array")] [u8; 32]);

impl ConfigRevision {
    /// Construit la révision depuis ses octets bruts.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Octets bruts de la révision.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lit la révision depuis 64 caractères hexadécimaux.
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text, "revision").map(Self)
    }

    /// Représentation hexadécimale minuscule.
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
    /// Construit la clé depuis ses octets bruts.
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Octets bruts de la clé.
    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lit la clé depuis 64 caractères hexadécimaux.
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text, "public_key").map(Self)
    }

    /// Représentation hexadécimale minuscule.
    pub fn to_hex(&self) -> String {
        hex::encode(self.0)
    }
}

impl Signature {
    /// Construit la signature depuis ses octets bruts.
    pub fn from_bytes(bytes: [u8; 64]) -> Self {
        Self(bytes)
    }

    /// Octets bruts de la signature.
    pub fn as_bytes(&self) -> &[u8; 64] {
        &self.0
    }
}

impl Challenge {
    /// Construit le défi depuis ses octets bruts.
    pub fn from_bytes(bytes: [u8; CHALLENGE_BYTES]) -> Self {
        Self(bytes)
    }

    /// Octets bruts du défi.
    pub fn as_bytes(&self) -> &[u8; CHALLENGE_BYTES] {
        &self.0
    }
}

impl AdminToken {
    /// Construit le jeton depuis ses octets bruts.
    pub fn from_bytes(bytes: [u8; ADMIN_TOKEN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Octets bruts du jeton.
    pub fn as_bytes(&self) -> &[u8; ADMIN_TOKEN_BYTES] {
        &self.0
    }

    /// Lit le jeton depuis 32 caractères hexadécimaux (tel qu'affiché dans les logs).
    pub fn from_hex(text: &str) -> Result<Self, ValidationError> {
        decode_hex(text.trim(), "admin_token").map(Self)
    }

    /// Représentation hexadécimale minuscule, à afficher dans les logs.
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
    /// Le jeton est un secret : il n'apparaît pas dans les traces de débogage.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AdminToken(…)")
    }
}

/// Sérialisation d'un tableau d'octets de taille fixe en chaîne hexadécimale.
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
