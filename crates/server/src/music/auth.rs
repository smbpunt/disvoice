//! Who is let in as the music program (F545): the key that the admin
//! declared, proved by a signature that covers the certificate of this very
//! server. Pure.

use disvoice_protocol::companion::{
    CompanionAuth, CompanionRefusal, FromCompanion, companion_auth_payload,
};
use disvoice_protocol::{Challenge, is_accepted_version};
use ed25519_dalek::{Signature, VerifyingKey};

use crate::playback::settings::CompanionKey;

/// What the server knows of the connection to check.
pub(super) struct Expected<'a> {
    /// Challenge sent in `hello`, for this connection only.
    pub(super) challenge: &'a Challenge,
    /// SHA-256 fingerprint of the certificate of the server: a program that
    /// saw another one, shown by someone in between, signed something else.
    pub(super) certificate: &'a [u8; 32],
    /// Key declared by the admin, if there is one.
    pub(super) declared: Option<CompanionKey>,
}

/// Lets the program in, or says why not.
pub(super) fn check(auth: &CompanionAuth, expected: &Expected<'_>) -> Result<(), CompanionRefusal> {
    if !is_accepted_version(auth.protocol_version) {
        return Err(CompanionRefusal::UnsupportedVersion);
    }
    let declared = expected.declared.map(CompanionKey::get);
    if declared != Some(auth.public_key) {
        return Err(CompanionRefusal::UnknownKey);
    }
    let signed = companion_auth_payload(
        expected.challenge,
        expected.certificate,
        auth.protocol_version,
        &auth.version,
    );
    let signature = Signature::from_bytes(auth.signature.as_bytes());
    VerifyingKey::from_bytes(auth.public_key.as_bytes())
        .and_then(|key| key.verify_strict(&signed, &signature))
        .map_err(|_| CompanionRefusal::InvalidSignature)
}

/// First message of a program.
#[derive(Debug)]
pub(super) enum First {
    /// A readable `auth`.
    Auth(Box<CompanionAuth>),
    /// An `auth` of a protocol version no longer accepted, unreadable here.
    Outdated,
    /// Anything else.
    Unreadable,
}

/// Reads the first message.
pub(super) fn first(text: &str) -> First {
    match serde_json::from_str(text) {
        Ok(FromCompanion::Auth(auth)) => First::Auth(Box::new(auth)),
        Ok(
            FromCompanion::Status(_)
            | FromCompanion::Described { .. }
            | FromCompanion::Found { .. }
            | FromCompanion::Listed { .. }
            | FromCompanion::Failed { .. }
            | FromCompanion::Opened { .. }
            | FromCompanion::End { .. }
            | FromCompanion::StreamFailed { .. },
        ) => First::Unreadable,
        Err(_) if is_outdated(text) => First::Outdated,
        Err(_) => First::Unreadable,
    }
}

fn is_outdated(text: &str) -> bool {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(text) else {
        return false;
    };
    let version = value.get("protocol_version").and_then(|v| v.as_u64());
    let version = version.and_then(|version| u32::try_from(version).ok());
    value.get("type").is_some_and(|kind| kind == "auth")
        && version.is_some_and(|version| !is_accepted_version(version))
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::companion::CompanionVersion;
    use disvoice_protocol::{OLDEST_PROTOCOL_VERSION, PROTOCOL_VERSION, PublicKey, auth_payload};
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;

    const CERTIFICATE: [u8; 32] = [7; 32];

    fn challenge() -> Challenge {
        Challenge::from_bytes([1; 32])
    }

    fn key(seed: u8) -> SigningKey {
        SigningKey::from_bytes(&[seed; 32])
    }

    fn public(key: &SigningKey) -> PublicKey {
        PublicKey::from_bytes(key.verifying_key().to_bytes())
    }

    /// `auth` that shows the key of `shown` and is signed by `signer`.
    fn auth(shown: &SigningKey, signer: &SigningKey, signed: &[u8]) -> CompanionAuth {
        CompanionAuth {
            protocol_version: PROTOCOL_VERSION,
            public_key: public(shown),
            signature: disvoice_protocol::Signature::from_bytes(signer.sign(signed).to_bytes()),
            version: CompanionVersion::new("1.0").unwrap(),
        }
    }

    fn payload(challenge: &Challenge, certificate: &[u8; 32], version: &str) -> Vec<u8> {
        let version = CompanionVersion::new(version).unwrap();
        companion_auth_payload(challenge, certificate, PROTOCOL_VERSION, &version)
    }

    fn checked(
        auth: &CompanionAuth,
        declared: Option<&SigningKey>,
    ) -> Result<(), CompanionRefusal> {
        let expected = Expected {
            challenge: &challenge(),
            certificate: &CERTIFICATE,
            declared: declared.map(|key| CompanionKey::new(public(key)).unwrap()),
        };
        check(auth, &expected)
    }

    /// F545: the declared key, over this challenge, this certificate and this
    /// version; nothing else.
    #[test]
    fn only_the_declared_key_with_its_own_proof_is_let_in() {
        let (ours, other) = (key(9), key(8));
        let right = payload(&challenge(), &CERTIFICATE, "1.0");
        let good = auth(&ours, &ours, &right);
        assert_eq!(checked(&good, Some(&ours)), Ok(()));
        for declared in [None, Some(&other)] {
            let refused = checked(&good, declared);
            assert_eq!(refused, Err(CompanionRefusal::UnknownKey));
        }
        let forged = auth(&ours, &other, &right);
        let wrong = [
            payload(&Challenge::from_bytes([2; 32]), &CERTIFICATE, "1.0"),
            payload(&challenge(), &[8; 32], "1.0"),
            payload(&challenge(), &CERTIFICATE, "1.1"),
            // What a member signs proves nothing here.
            auth_payload(&challenge(), &CERTIFICATE),
        ];
        let wrong = wrong.iter().map(|signed| auth(&ours, &ours, signed));
        for refused in wrong.chain([forged]) {
            let got = checked(&refused, Some(&ours));
            assert_eq!(got, Err(CompanionRefusal::InvalidSignature));
        }
    }

    /// F623: a newer program is let in, and its proof covers its own version.
    #[test]
    fn a_newer_program_is_let_in() {
        let ours = key(9);
        let version = CompanionVersion::new("1.0").unwrap();
        for protocol_version in [
            OLDEST_PROTOCOL_VERSION,
            PROTOCOL_VERSION,
            PROTOCOL_VERSION + 1,
        ] {
            let signed =
                companion_auth_payload(&challenge(), &CERTIFICATE, protocol_version, &version);
            let mut newer = auth(&ours, &ours, &signed);
            newer.protocol_version = protocol_version;
            assert_eq!(checked(&newer, Some(&ours)), Ok(()), "{protocol_version}");
        }
    }

    /// The version is told first: it is what the admin has to change.
    #[test]
    fn an_outdated_version_is_told_as_such() {
        let ours = key(9);
        let mut old = auth(&ours, &ours, b"anything");
        old.protocol_version = OLDEST_PROTOCOL_VERSION - 1;
        let refused = Err(CompanionRefusal::UnsupportedVersion);
        assert_eq!(checked(&old, None), refused);
        let text = serde_json::to_string(&FromCompanion::Auth(old)).unwrap();
        assert!(matches!(first(&text), First::Auth(_)));

        let unreadable = |version: u32| {
            format!(r#"{{"type":"auth","protocol_version":{version},"proof":"another"}}"#)
        };
        let outdated = first(&unreadable(OLDEST_PROTOCOL_VERSION - 1));
        assert!(matches!(outdated, First::Outdated));
        for text in [
            &unreadable(PROTOCOL_VERSION),
            &unreadable(PROTOCOL_VERSION + 1),
            r#"{"type":"status","protocol_version":2}"#,
            r#"{"type":"status","state":"ready","yt_dlp":"1"}"#,
            "{",
        ] {
            assert!(matches!(first(text), First::Unreadable), "{text}");
        }
    }
}
