//! The last picture of each server, in the client folder (F363): one
//! file per server in `server-photos/`, named after the SHA-256 of its
//! address (a short name, whatever the length of the host), holding the
//! address, a line feed, the identifier of the picture, a line feed, then
//! its encoded bytes as the server sent them. Blocking calls, outside
//! Tokio tasks. At launch, every file of the folder that is not the
//! readable picture of a listed server is erased: a damaged file, a
//! picture a tile cannot show (fetched again at connection), a leftover
//! `.tmp`, the file of a server removed.

use std::collections::HashMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use disvoice_protocol::{AvatarId, MAX_AVATAR_BYTES, MAX_AVATAR_ID_CHARS};
use sha2::{Digest, Sha256};

use super::Kept;
use crate::address::ServerAddress;
use crate::files::display::photo_fits;
use crate::files::{Visibility, write_atomic};

/// Folder of the pictures in the client folder.
pub(crate) const FOLDER: &str = "server-photos";

/// Extension of a picture file.
const EXTENSION: &str = "photo";

/// Longest address line read: a host of 253 characters and a port, with
/// room to spare.
const MAX_ADDRESS_BYTES: u64 = 512;

/// Largest file read: an address, an identifier, their line feeds and a
/// picture.
const MAX_FILE_BYTES: u64 = MAX_ADDRESS_BYTES + MAX_AVATAR_ID_CHARS as u64 + 2 + MAX_AVATAR_BYTES;

/// File of the picture of the server at `address`.
pub(crate) fn path(dir: &Path, address: &ServerAddress) -> PathBuf {
    let name = file_name(address);
    dir.join(FOLDER).join(name).with_extension(EXTENSION)
}

/// Name, without extension, of the file kept for the server at `address`:
/// the SHA-256 of the address.
pub(crate) fn file_name(address: &ServerAddress) -> String {
    hex::encode(Sha256::digest(address.to_string().as_bytes()))
}

/// The pictures of the servers of `listed`; every other file of the
/// folder is erased. A missing folder gives none.
pub(crate) fn load(dir: &Path, listed: &[ServerAddress]) -> HashMap<ServerAddress, Kept> {
    let Ok(entries) = std::fs::read_dir(dir.join(FOLDER)) else {
        return HashMap::new();
    };
    let mut kept = HashMap::new();
    for file in entries.filter_map(Result::ok).map(|entry| entry.path()) {
        let picture = read(&file)
            .filter(|(address, _)| listed.contains(address) && path(dir, address) == file);
        match picture {
            Some((address, picture)) => {
                kept.insert(address, picture);
            }
            None => erase(&file),
        }
    }
    kept
}

/// Erases a file of the folder that holds no picture to keep.
fn erase(file: &Path) {
    if let Err(error) = std::fs::remove_file(file) {
        tracing::warn!("stale server picture file not erased: {error}");
    }
}

/// A picture file, if it holds an address, an identifier and a picture a
/// tile can show.
fn read(file: &Path) -> Option<(ServerAddress, Kept)> {
    if file.extension()? != EXTENSION {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(file)
        .ok()?
        .take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return None;
    }
    let (address, rest) = line(&bytes)?;
    let (avatar, picture) = line(rest)?;
    if !photo_fits(picture) {
        return None;
    }
    let kept = Kept {
        avatar: AvatarId::new(avatar).ok()?,
        bytes: Arc::from(picture),
    };
    Some((address.parse().ok()?, kept))
}

/// The text before the first line feed, and what follows it.
fn line(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let split = bytes.iter().position(|byte| *byte == b'\n')?;
    let text = std::str::from_utf8(bytes.get(..split)?).ok()?;
    Some((text, bytes.get(split + 1..)?))
}

/// Writes the picture of the server at `address`, replacing the former.
pub(crate) fn save(dir: &Path, address: &ServerAddress, kept: &Kept) -> std::io::Result<()> {
    let address_line = address.to_string();
    let mut contents =
        Vec::with_capacity(address_line.len() + kept.avatar.as_str().len() + 2 + kept.bytes.len());
    for text in [address_line.as_str(), kept.avatar.as_str()] {
        contents.extend_from_slice(text.as_bytes());
        contents.push(b'\n');
    }
    contents.extend_from_slice(&kept.bytes);
    write_atomic(&path(dir, address), &contents, Visibility::Default)
}

/// Erases the picture of the server at `address`; none is not an error.
pub(crate) fn forget(dir: &Path, address: &ServerAddress) -> std::io::Result<()> {
    match std::fs::remove_file(path(dir, address)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        other => other,
    }
}
