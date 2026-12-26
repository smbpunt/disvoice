//! What makes an archive the one published by the project of `yt-dlp`: its
//! sum, in a list signed by the key of the project. That key is part of this
//! program: none is ever downloaded.

use pgp::composed::{Deserializable, DetachedSignature, SignedPublicKey};
use pgp::types::KeyDetails;

/// Public key of the releases of `yt-dlp`, "yt-dlp signing key". Taken on
/// 26 December 2026 from `public.key`, at the root of the repository of the
/// project (<https://github.com/yt-dlp/yt-dlp/blob/master/public.key>).
const OFFICIAL: &str = include_str!("yt-dlp-public.key");

/// Its fingerprint, compared by hand with the one that `gpg` gives for the
/// file of the project.
const OFFICIAL_FINGERPRINT: &str = "ac0cbbe6848d6a873464af4e57cf65933b5a7581";

/// Why an archive is not trusted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum TrustError {
    /// The key of the program is not the one expected.
    #[error("unusable public key")]
    Key,
    /// Not a signature, or not that of this list by this key.
    #[error("wrong signature")]
    Signature,
    /// The list does not give one sum, and only one, for this file.
    #[error("no sum for this file")]
    NoSum,
    /// The file is not the one of the list.
    #[error("wrong sum")]
    Sum,
}

/// Key that signs the releases.
pub struct ReleaseKey(SignedPublicKey);

impl ReleaseKey {
    /// The one of `yt-dlp`.
    pub fn official() -> Result<Self, TrustError> {
        Self::read(OFFICIAL, OFFICIAL_FINGERPRINT)
    }

    /// Reads an armored public key, which must have this fingerprint, in
    /// lowercase.
    pub fn read(armored: &str, fingerprint: &str) -> Result<Self, TrustError> {
        let (key, _) = SignedPublicKey::from_string(armored).map_err(|_| TrustError::Key)?;
        if hex::encode(key.fingerprint().as_bytes()) != fingerprint {
            return Err(TrustError::Key);
        }
        Ok(Self(key))
    }

    /// Reads the sum of the file `name` in the list `sums`, once `signature`
    /// proves that this key signed that very list.
    pub(super) fn signed_sum(
        &self,
        sums: &[u8],
        signature: &[u8],
        name: &str,
    ) -> Result<[u8; 32], TrustError> {
        let signature =
            DetachedSignature::from_bytes(signature).map_err(|_| TrustError::Signature)?;
        signature
            .verify(&self.0, sums)
            .map_err(|_| TrustError::Signature)?;
        sum_of(sums, name).ok_or(TrustError::NoSum)
    }
}

/// Sum of the file `name`, in the lines `<sum>  <name>` of `sha256sum`.
fn sum_of(sums: &[u8], name: &str) -> Option<[u8; 32]> {
    let mut found = std::str::from_utf8(sums)
        .ok()?
        .lines()
        .filter_map(|line| line.split_once("  "))
        .filter(|(_, named)| *named == name);
    let (sum, _) = found.next()?;
    if found.next().is_some() {
        return None;
    }
    let mut bytes = [0; 32];
    hex::decode_to_slice(sum, &mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Files of the release 2026.12.22.232701 of `yt-dlp-nightly-builds`.
    const SUMS: &[u8] = include_bytes!("../../tests/release/SHA2-256SUMS");
    const SIGNATURE: &[u8] = include_bytes!("../../tests/release/SHA2-256SUMS.sig");
    const NAME: &str = "yt-dlp_musllinux.zip";

    /// F550: the key kept here is the one that signs the real releases.
    #[test]
    fn a_real_release_is_accepted() {
        let key = ReleaseKey::official().unwrap();
        let sum = key.signed_sum(SUMS, SIGNATURE, NAME).unwrap();
        assert_eq!(
            hex::encode(sum),
            "fe662c4d439977490938a97d0116729f99cf45255bf0430fda3937ba084eb296"
        );
        let missing = key.signed_sum(SUMS, SIGNATURE, "yt-dlp_other.zip");
        assert_eq!(missing, Err(TrustError::NoSum));
    }

    /// F550: one bit changed anywhere in the list or in its signature.
    #[test]
    fn a_list_or_a_signature_changed_anywhere_is_refused() {
        let key = ReleaseKey::official().unwrap();
        let refused = |sums: &[u8], signature: &[u8]| {
            let result = key.signed_sum(sums, signature, NAME);
            assert_eq!(result, Err(TrustError::Signature));
        };
        for place in (0..SUMS.len()).step_by(97) {
            let mut sums = SUMS.to_vec();
            sums[place] ^= 1;
            refused(&sums, SIGNATURE);
        }
        // Its type, its date, then the signature itself. Outside of them, a
        // few bytes only help to find the key.
        for place in [3, 4, 36, 60, 100, 300, SIGNATURE.len() - 1] {
            let mut signature = SIGNATURE.to_vec();
            signature[place] ^= 1;
            refused(SUMS, &signature);
        }
        refused(SUMS, b"");
        refused(SUMS, b"not a signature");
        refused(SUMS, &SIGNATURE[..SIGNATURE.len() - 1]);
        refused(&[SUMS, b"\n"].concat(), SIGNATURE);
        refused(b"", SIGNATURE);
    }

    #[test]
    fn another_key_is_refused() {
        let other = OFFICIAL_FINGERPRINT.replace("ac0c", "ac0d");
        assert!(matches!(
            ReleaseKey::read(OFFICIAL, &other),
            Err(TrustError::Key)
        ));
        assert!(matches!(
            ReleaseKey::read("nothing", OFFICIAL_FINGERPRINT),
            Err(TrustError::Key)
        ));
    }

    #[test]
    fn a_sum_is_read_whole_and_once() {
        let sum = "ab".repeat(32);
        let read = |list: String| sum_of(list.as_bytes(), "file");
        assert_eq!(read(format!("00  other\n{sum}  file\n")), Some([0xab; 32]));
        for refused in [
            String::new(),
            format!("{sum}  files\n"),
            format!("{sum} file\n"),
            format!("{sum}  file\n{sum}  file\n"),
            format!("{sum}ab  file\n"),
            format!("{}  file\n", &sum[2..]),
            format!("{}zz  file\n", &sum[2..]),
        ] {
            assert_eq!(read(refused.clone()), None, "{refused}");
        }
    }
}
