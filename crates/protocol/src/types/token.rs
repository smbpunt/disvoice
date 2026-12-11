//! File token of a session (F230), encoded in base64url without padding.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::constants::FILE_TOKEN_BYTES;
use crate::error::ValidationError;

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Length of the encoded token: 32 bytes in base64url without padding.
const ENCODED_CHARS: usize = 43;

/// Secret given to a WebSocket session by `welcome`, carried by each of its
/// HTTP requests (`Authorization: Bearer …`), never in an address; it dies
/// with the session. 32 random bytes; in JSON, 43 base64url characters
/// without padding.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct FileToken([u8; FILE_TOKEN_BYTES]);

impl FileToken {
    /// Token made of these (random) bytes.
    pub fn from_bytes(bytes: [u8; FILE_TOKEN_BYTES]) -> Self {
        Self(bytes)
    }

    /// Raw bytes of the token.
    pub fn as_bytes(&self) -> &[u8; FILE_TOKEN_BYTES] {
        &self.0
    }

    /// Encoded form, as sent in JSON and in the `Authorization` header.
    pub fn encode(&self) -> String {
        let mut text = String::with_capacity(ENCODED_CHARS);
        for chunk in self.0.chunks(3) {
            let bytes = [
                chunk[0],
                *chunk.get(1).unwrap_or(&0),
                *chunk.get(2).unwrap_or(&0),
            ];
            let group = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
            let sextets = chunk.len() + 1;
            for index in 0..sextets {
                let shift = 18 - 6 * index;
                text.push(char::from(ALPHABET[((group >> shift) & 0x3f) as usize]));
            }
        }
        text
    }

    /// Reads the encoded form; rejects any other length or character, and
    /// non-zero trailing bits.
    pub fn parse(text: &str) -> Result<Self, ValidationError> {
        let invalid = ValidationError::InvalidBase64 {
            field: "file_token",
            expected_bytes: FILE_TOKEN_BYTES,
        };
        if text.len() != ENCODED_CHARS {
            return Err(invalid);
        }
        let mut sextets = [0u8; ENCODED_CHARS];
        for (slot, byte) in sextets.iter_mut().zip(text.bytes()) {
            let position = ALPHABET.iter().position(|&letter| letter == byte);
            *slot = position.ok_or_else(|| invalid.clone())? as u8;
        }
        let mut bytes = [0u8; FILE_TOKEN_BYTES];
        for (chunk, output) in sextets.chunks(4).zip(bytes.chunks_mut(3)) {
            let group = chunk
                .iter()
                .enumerate()
                .fold(0u32, |group, (index, &sextet)| {
                    group | (u32::from(sextet) << (18 - 6 * index))
                });
            let [_, first, second, third] = group.to_be_bytes();
            for (slot, value) in output.iter_mut().zip([first, second, third]) {
                *slot = value;
            }
        }
        let token = Self(bytes);
        // Non-canonical form: the trailing bits of the last character
        // must be zero, so that a token has a single encoding.
        if token.encode() != text {
            return Err(invalid);
        }
        Ok(token)
    }
}

impl fmt::Debug for FileToken {
    /// Never shows the secret, even in logs.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FileToken(…)")
    }
}

impl Serialize for FileToken {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.encode())
    }
}

impl<'de> Deserialize<'de> for FileToken {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = String::deserialize(deserializer)?;
        Self::parse(&raw).map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_in_43_base64url_characters() {
        let token = FileToken::from_bytes([0xff; FILE_TOKEN_BYTES]);
        let text = token.encode();
        assert_eq!(text.len(), 43);
        assert!(text.starts_with("____"));
        assert_eq!(FileToken::parse(&text).unwrap(), token);
        let zero = FileToken::from_bytes([0; FILE_TOKEN_BYTES]);
        assert_eq!(zero.encode(), "A".repeat(43));
    }

    #[test]
    fn round_trips_every_byte_value() {
        let mut bytes = [0u8; FILE_TOKEN_BYTES];
        for start in [0u8, 32, 64, 96, 128, 160, 192, 224] {
            for (index, byte) in bytes.iter_mut().enumerate() {
                *byte = start.wrapping_add(index as u8);
            }
            let token = FileToken::from_bytes(bytes);
            let json = serde_json::to_string(&token).unwrap();
            assert_eq!(serde_json::from_str::<FileToken>(&json).unwrap(), token);
        }
    }

    #[test]
    fn rejects_other_forms() {
        let valid = FileToken::from_bytes([7; FILE_TOKEN_BYTES]).encode();
        assert!(FileToken::parse(&valid[..42]).is_err());
        assert!(FileToken::parse(&format!("{valid}A")).is_err());
        assert!(FileToken::parse(&format!("{}=", &valid[..42])).is_err());
        assert!(FileToken::parse(&format!("{}+", &valid[..42])).is_err());
        // Last character with non-zero trailing bits.
        assert!(FileToken::parse(&format!("{}B", "A".repeat(42))).is_err());
        assert!(FileToken::parse(&format!("{}E", "A".repeat(42))).is_ok());
    }

    #[test]
    fn debug_hides_the_secret() {
        let token = FileToken::from_bytes([0xcd; FILE_TOKEN_BYTES]);
        assert!(!format!("{token:?}").contains(&token.encode()[..4]));
    }
}
