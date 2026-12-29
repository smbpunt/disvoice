//! Key of the fake music program.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use anyhow::Context;
use disvoice_protocol::PublicKey;
use ed25519_dalek::{Signature, Signer, SigningKey};

/// File of the key, in the folder of this tool.
const FILE: &str = "loadtest-music.key";

/// Private key of the fake program.
#[derive(Clone)]
pub(in crate::loadtest) struct MusicKey(SigningKey);

impl MusicKey {
    /// Reads the key of this folder, or makes one.
    pub(in crate::loadtest) fn load_or_create(dir: &Path) -> anyhow::Result<Self> {
        let path = dir.join(FILE);
        let mut secret = [0; 32];
        if path.exists() {
            let text = std::fs::read_to_string(&path)?;
            hex::decode_to_slice(text.trim(), &mut secret)
                .with_context(|| format!("damaged key: {}", path.display()))?;
        } else {
            getrandom::fill(&mut secret).context("random key")?;
            std::fs::create_dir_all(dir)?;
            write_private(&path, &hex::encode(secret))?;
        }
        Ok(Self(SigningKey::from_bytes(&secret)))
    }

    /// Public half, that the server declares.
    pub(in crate::loadtest) fn public(&self) -> PublicKey {
        PublicKey::from_bytes(self.0.verifying_key().to_bytes())
    }

    pub(super) fn sign(&self, payload: &[u8]) -> Signature {
        self.0.sign(payload)
    }
}

/// Writes a file that its owner alone reads: a real server may have declared
/// this key.
fn write_private(path: &Path, text: &str) -> std::io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)?.write_all(text.as_bytes())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    #[test]
    fn the_key_is_made_once_and_private() {
        let folder = tempfile::tempdir().unwrap();
        let first = MusicKey::load_or_create(folder.path()).unwrap();
        let mode = std::fs::metadata(folder.path().join(FILE)).unwrap();
        assert_eq!(mode.permissions().mode() & 0o777, 0o600);
        let second = MusicKey::load_or_create(folder.path()).unwrap();
        assert_eq!(first.public(), second.public());
    }
}
