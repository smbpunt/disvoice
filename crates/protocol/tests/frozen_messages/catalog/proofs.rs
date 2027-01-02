//! Signatures that prove an identity: what is signed is part of the protocol.

use disvoice_protocol::companion::{CompanionVersion, companion_auth_payload};
use disvoice_protocol::{Challenge, PublicKey, Signature, auth_payload};
use ed25519_dalek::{Signer, SigningKey};
use serde::{Deserialize, Serialize};

use super::shared::text;

/// Key of nobody, known to all: it only signs these examples.
const SECRET: [u8; 32] = [0x01; 32];

const CERTIFICATE: [u8; 32] = [0x7e; 32];

/// A signature, and all that it covers.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Proof {
    pub public_key: PublicKey,
    pub challenge: Challenge,
    /// SHA-256 fingerprint of the certificate, in hexadecimal.
    pub certificate: String,
    /// For the music program only: protocol version and its own.
    pub program: Option<(u32, CompanionVersion)>,
    pub signature: Signature,
}

impl Proof {
    fn of(program: Option<(u32, CompanionVersion)>) -> Self {
        let key = SigningKey::from_bytes(&SECRET);
        let mut proof = Self {
            public_key: PublicKey::from_bytes(key.verifying_key().to_bytes()),
            challenge: Challenge::from_bytes([0x5c; 32]),
            certificate: hex::encode(CERTIFICATE),
            program,
            signature: Signature::from_bytes([0; 64]),
        };
        proof.signature = Signature::from_bytes(key.sign(&proof.payload()).to_bytes());
        proof
    }

    /// What this version signs for it.
    pub fn payload(&self) -> Vec<u8> {
        let mut certificate = [0; 32];
        hex::decode_to_slice(&self.certificate, &mut certificate).unwrap();
        match &self.program {
            Some((protocol, version)) => {
                companion_auth_payload(&self.challenge, &certificate, *protocol, version)
            }
            None => auth_payload(&self.challenge, &certificate),
        }
    }
}

/// Signatures of a member and of a music program.
pub fn proofs() -> Vec<(&'static str, Proof)> {
    vec![
        ("member", Proof::of(None)),
        ("music program", Proof::of(Some((18, text("0.17.0"))))),
    ]
}
