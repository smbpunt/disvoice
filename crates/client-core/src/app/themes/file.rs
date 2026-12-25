//! Form of the file of an imported theme in the client folder: the theme and
//! its prepared image in one file, so that writing it is a single rename. An
//! interruption leaves the former or the new one, never a half, nor an image
//! without its theme.
//!
//! In order: the SHA-256 of all that follows its line, the name, the length
//! of the theme, each on its line; then the theme as its author wrote it, and
//! the image up to the end, if there is one.

use std::sync::Arc;

use disvoice_theme::{
    MAX_PREPARED_BYTES, MAX_THEME_BYTES, ProblemKind, Rejected, Theme, ThemeName,
};
use sha2::{Digest as _, Sha256};

use super::library::{Content, Entry, ImportedId, ThemeFault};

/// Room for the three lines before the theme: a digest, a name of 64
/// characters and a length.
const MAX_HEAD_BYTES: u64 = 512;

/// Greatest weight of a file.
pub(super) const MAX_FILE_BYTES: u64 = MAX_HEAD_BYTES + MAX_THEME_BYTES as u64 + MAX_PREPARED_BYTES;

/// The file of a theme, and its digest. `name` is that `theme` carries.
pub(super) fn encode(
    name: &ThemeName,
    theme: &[u8],
    picture: Option<&[u8]>,
) -> (Vec<u8>, [u8; 32]) {
    let head = format!("{name}\n{}\n", theme.len());
    sealed(&[head.as_bytes(), theme, picture.unwrap_or_default()].concat())
}

/// A file made of `rest` behind the line of its digest, and that digest.
pub(super) fn sealed(rest: &[u8]) -> (Vec<u8>, [u8; 32]) {
    let digest: [u8; 32] = Sha256::digest(rest).into();
    let mut file = hex::encode(digest).into_bytes();
    file.push(b'\n');
    file.extend_from_slice(rest);
    (file, digest)
}

/// The digest of a [`sealed`] file and what follows its line, if they match.
pub(super) fn unsealed(file: &[u8]) -> Option<([u8; 32], &[u8])> {
    let (written, rest) = line(file)?;
    let digest: [u8; 32] = Sha256::digest(rest).into();
    (written == hex::encode(digest)).then_some((digest, rest))
}

/// The theme a file holds, and its image.
type Read<'a> = (Content, Option<&'a [u8]>);

/// Reads the file of the theme `id`: its bytes, or only the first ones of a
/// file that is too heavy.
pub(super) fn decode(id: ImportedId, file: &[u8]) -> (Entry, Option<&[u8]>) {
    let named = line(file).and_then(|(_, rest)| line(rest));
    // The identifier comes from the name: a damaged one does not match.
    let name = named
        .and_then(|(name, _)| ThemeName::imported(name).ok())
        .filter(|name| ImportedId::of(name) == id);
    let (content, picture) = match content(file, name.as_ref()) {
        Ok((content, picture)) => (Ok(content), picture),
        Err(fault) => (Err(fault), None),
    };
    (Entry { id, name, content }, picture)
}

fn content<'a>(file: &'a [u8], name: Option<&ThemeName>) -> Result<Read<'a>, ThemeFault> {
    if file.len() as u64 > MAX_FILE_BYTES {
        return Err(ThemeFault::TooHeavy);
    }
    let (digest, rest) = unsealed(file).ok_or(ThemeFault::Damaged)?;
    let (theme, picture) = parts(rest).ok_or(ThemeFault::Damaged)?;
    let theme = Theme::parse(theme).map_err(|rejected| fault_of(&rejected))?;
    let picture = Some(picture).filter(|picture| !picture.is_empty());
    let whole = Some(&theme.name) == name && theme.backdrop.image.is_some() == picture.is_some();
    if !whole {
        return Err(ThemeFault::Damaged);
    }
    let theme = Arc::new(theme);
    Ok((Content { theme, digest }, picture))
}

/// The theme and the image, from what follows the digest.
fn parts(rest: &[u8]) -> Option<(&[u8], &[u8])> {
    let (_, rest) = line(rest)?;
    let (length, rest) = line(rest)?;
    rest.split_at_checked(length.parse().ok()?)
}

fn fault_of(rejected: &Rejected) -> ThemeFault {
    let mut problems = rejected.problems().iter();
    if problems.any(|problem| problem.kind == ProblemKind::NewerFormat) {
        ThemeFault::NewerFormat
    } else {
        ThemeFault::Damaged
    }
}

/// The text before the first line feed, and what follows it.
pub(super) fn line(bytes: &[u8]) -> Option<(&str, &[u8])> {
    let end = bytes.iter().position(|byte| *byte == b'\n')?;
    let text = std::str::from_utf8(bytes.get(..end)?).ok()?;
    Some((text, bytes.get(end + 1..)?))
}
