//! Key of the program (F545): an Ed25519 pair made at the first start. The
//! admin declares its public half in the file of the server; the secret half
//! never leaves its file.

use std::fmt;
use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use disvoice_protocol::companion::{CompanionAuth, CompanionVersion, companion_auth_payload};
use disvoice_protocol::{Challenge, PROTOCOL_VERSION, PublicKey, Signature};
use ed25519_dalek::{Signer, SigningKey};

/// Name of the key file in the data folder.
pub const KEY_FILE: &str = "music.key";

/// Mode of the key file: read and written by its owner alone.
const PRIVATE: u32 = 0o600;

/// Key that cannot be read or made.
#[derive(Debug, thiserror::Error)]
pub enum KeyError {
    /// Reading or writing the file.
    #[error("key file: {0}")]
    Io(#[from] io::Error),
    /// The file is not a key. It is left as it is: replacing it would
    /// silently change the key declared on the server.
    #[error("{KEY_FILE} is damaged: restore it, or remove it to make a new key")]
    Damaged,
    /// No random numbers.
    #[error("random numbers unavailable: {0}")]
    Random(getrandom::Error),
}

/// Key pair of the program.
pub struct CompanionKey(SigningKey);

impl CompanionKey {
    /// Reads the key of the data folder, or makes one at the first start.
    pub fn load_or_create(folder: &Path) -> Result<Self, KeyError> {
        let path = folder.join(KEY_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => {
                keep_private(&path);
                let mut secret = [0; 32];
                hex::decode_to_slice(text.trim(), &mut secret).map_err(|_| KeyError::Damaged)?;
                Ok(Self(SigningKey::from_bytes(&secret)))
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                let mut secret = [0; 32];
                getrandom::fill(&mut secret).map_err(KeyError::Random)?;
                write_private(folder, &path, &hex::encode(secret))?;
                Ok(Self(SigningKey::from_bytes(&secret)))
            }
            Err(error) if error.kind() == io::ErrorKind::InvalidData => Err(KeyError::Damaged),
            Err(error) => Err(error.into()),
        }
    }

    /// Public key, to declare as `companion_key` on the server.
    pub fn public_key(&self) -> PublicKey {
        PublicKey::from_bytes(self.0.verifying_key().to_bytes())
    }

    /// Answer to the challenge of a server that showed this certificate.
    pub(crate) fn prove(
        &self,
        challenge: &Challenge,
        certificate: &[u8; 32],
        version: CompanionVersion,
    ) -> CompanionAuth {
        let payload = companion_auth_payload(challenge, certificate, PROTOCOL_VERSION, &version);
        CompanionAuth {
            protocol_version: PROTOCOL_VERSION,
            public_key: self.public_key(),
            signature: Signature::from_bytes(self.0.sign(&payload).to_bytes()),
            version,
        }
    }
}

impl fmt::Debug for CompanionKey {
    /// Only the public half: the secret one never reaches a log.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "CompanionKey({})", self.public_key().to_hex())
    }
}

/// Closes a key file that others can read, one copied by hand for example.
/// Where that is impossible (read-only folder, network drive), the admin is
/// told, and the key is used all the same.
fn keep_private(path: &Path) {
    let closed = fs::metadata(path).and_then(|file| {
        if file.permissions().mode() & 0o077 == 0 {
            return Ok(false);
        }
        fs::set_permissions(path, Permissions::from_mode(PRIVATE)).map(|()| true)
    });
    match closed {
        Ok(false) => {}
        Ok(true) => tracing::warn!("{KEY_FILE} could be read by other accounts: closed"),
        Err(error) => tracing::warn!("{KEY_FILE} can be read by other accounts: {error}"),
    }
}

/// Writes the key whole or not at all: a power cut never leaves half of it.
pub(crate) fn write_private(folder: &Path, path: &Path, text: &str) -> io::Result<()> {
    let temporary = path.with_extension("new");
    // One left by a power cut would keep its own mode.
    match fs::remove_file(&temporary) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        Ok(()) | Err(_) => {}
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(PRIVATE)
        .open(&temporary)?;
    writeln!(file, "{text}")?;
    file.sync_all()?;
    fs::rename(&temporary, path)?;
    File::open(folder)?.sync_all()
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::VerifyingKey;

    use super::*;

    fn mode(path: &Path) -> u32 {
        fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    /// F545: made at the first start, the same afterwards, readable by its
    /// owner alone.
    #[test]
    fn made_once_and_private() {
        let folder = tempfile::tempdir().unwrap();
        let first = CompanionKey::load_or_create(folder.path()).unwrap();
        let path = folder.path().join(KEY_FILE);
        assert_eq!(mode(&path), 0o600);
        let second = CompanionKey::load_or_create(folder.path()).unwrap();
        assert_eq!(first.public_key(), second.public_key());
        let elsewhere = tempfile::tempdir().unwrap();
        let other = CompanionKey::load_or_create(elsewhere.path()).unwrap();
        assert_ne!(first.public_key(), other.public_key());
        // Nothing else is left in the folder.
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1);

        fs::set_permissions(&path, Permissions::from_mode(0o644)).unwrap();
        CompanionKey::load_or_create(folder.path()).unwrap();
        assert_eq!(mode(&path), 0o600);
    }

    #[test]
    fn a_temporary_file_left_open_to_others_is_not_reused() {
        let folder = tempfile::tempdir().unwrap();
        let temporary = folder.path().join("music.new");
        fs::write(&temporary, "half").unwrap();
        fs::set_permissions(&temporary, Permissions::from_mode(0o666)).unwrap();
        CompanionKey::load_or_create(folder.path()).unwrap();
        assert_eq!(mode(&folder.path().join(KEY_FILE)), 0o600);
        assert!(!temporary.exists());
    }

    /// A key given as a read-only file is used.
    #[test]
    fn a_key_that_cannot_be_closed_is_still_read() {
        let folder = tempfile::tempdir().unwrap();
        let first = CompanionKey::load_or_create(folder.path()).unwrap();
        keep_private(Path::new("/nonexistent/music.key"));
        let path = folder.path().join(KEY_FILE);
        fs::set_permissions(&path, Permissions::from_mode(0o400)).unwrap();
        let second = CompanionKey::load_or_create(folder.path()).unwrap();
        assert_eq!(first.public_key(), second.public_key());
        assert_eq!(mode(&path), 0o400);
    }

    #[test]
    fn a_damaged_key_is_refused_and_kept() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(KEY_FILE);
        let short = "ab".repeat(31);
        for damaged in [&b""[..], b"zz", short.as_bytes(), b"\xff\xfe"] {
            fs::write(&path, damaged).unwrap();
            let refused = CompanionKey::load_or_create(folder.path());
            assert!(matches!(refused, Err(KeyError::Damaged)), "{damaged:?}");
            assert_eq!(fs::read(&path).unwrap(), damaged);
        }
    }

    /// The proof holds for this challenge, this certificate and this
    /// version only.
    #[test]
    fn the_proof_covers_the_connection() {
        let folder = tempfile::tempdir().unwrap();
        let key = CompanionKey::load_or_create(folder.path()).unwrap();
        let challenge = Challenge::from_bytes([5; 32]);
        let version = CompanionVersion::new("0.14.0").unwrap();
        let auth = key.prove(&challenge, &[6; 32], version.clone());
        assert_eq!(auth.public_key, key.public_key());
        let verifying = VerifyingKey::from_bytes(auth.public_key.as_bytes()).unwrap();
        let signature = ed25519_dalek::Signature::from_bytes(auth.signature.as_bytes());
        let holds = |challenge: &Challenge, certificate: [u8; 32]| {
            let payload =
                companion_auth_payload(challenge, &certificate, PROTOCOL_VERSION, &version);
            verifying.verify_strict(&payload, &signature).is_ok()
        };
        assert!(holds(&challenge, [6; 32]));
        assert!(!holds(&challenge, [7; 32]));
        assert!(!holds(&Challenge::from_bytes([4; 32]), [6; 32]));
    }

    #[test]
    fn debug_hides_the_secret() {
        let folder = tempfile::tempdir().unwrap();
        let key = CompanionKey::load_or_create(folder.path()).unwrap();
        let secret = fs::read_to_string(folder.path().join(KEY_FILE)).unwrap();
        assert!(!format!("{key:?}").contains(secret.trim()));
        assert!(format!("{key:?}").contains(&key.public_key().to_hex()));
    }
}
