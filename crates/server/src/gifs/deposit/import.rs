//! Import of one file of the drop folder (F274): its six first bytes tell
//! whether it is a GIF; it is then hashed while streaming, and the library
//! asked whether it knows the content and has room for it, before any copy;
//! then it is copied while streaming, like an upload (`files::receive`),
//! never held whole in memory, and the transaction of `store::admit`
//! decides. Symbolic links are not opened.

use std::io;
use std::path::Path;
use std::pin::Pin;

use disvoice_protocol::{FileSize, GifName};
use futures_util::{Stream, StreamExt};
use sha2::{Digest, Sha256};
use tokio::io::AsyncReadExt;

use super::super::intake::GifEntry;
use super::placeholder::Placeholder;
use super::rules::{Found, Refusal, library_name};
use super::store::{self, Admission, Dropped, Out};
use crate::files::{
    BlobHash, BlobStore, DiskBlobs, ReceiveError, SIGNATURE_BYTES, SettleError, Signature, place,
    receive,
};
use crate::net::Context;
use crate::storage::StoreError;

/// Bytes read at a time.
const CHUNK: usize = 64 * 1024;

/// A content being written on the disk.
type Writer = <DiskBlobs as BlobStore>::Writer;

/// What became of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// It entered the library under this name.
    Imported(GifName),
    /// It stays out.
    Out(Out),
    /// It changed while being read: looked at again later.
    Changed,
}

/// Why a file could not be imported.
#[derive(Debug, thiserror::Error)]
pub(crate) enum ImportError {
    /// The file itself could not be opened or read.
    #[error("unreadable: {0}")]
    Source(io::Error),
    /// Writing its copy failed.
    #[error("disk: {0}")]
    Disk(#[from] io::Error),
    /// The copy stopped.
    #[error(transparent)]
    Receive(#[from] ReceiveError),
    /// The database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// Putting it in place failed.
    #[error(transparent)]
    Settle(#[from] SettleError),
    /// No name could be made (never: the fallback name is valid).
    #[error("no name")]
    Name,
}

impl ImportError {
    /// Does the file stay out until it changes? Only when it cannot be read;
    /// a failure of the server is tried again at the next sweep.
    pub(crate) fn is_lasting(&self) -> bool {
        match self {
            ImportError::Source(_) | ImportError::Name => true,
            ImportError::Disk(_)
            | ImportError::Receive(_)
            | ImportError::Store(_)
            | ImportError::Settle(_) => false,
        }
    }
}

/// Opens `path` for reading, without following a symbolic link where the
/// system allows it.
async fn open(path: &Path) -> io::Result<tokio::fs::File> {
    let mut options = tokio::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0));
    options.open(path).await
}

/// The six first bytes of `file`, or fewer if it is shorter.
async fn signature(file: &mut tokio::fs::File) -> io::Result<Signature> {
    let mut head = [0_u8; SIGNATURE_BYTES];
    let mut len = 0;
    while len < SIGNATURE_BYTES {
        let read = file.read(&mut head[len..]).await?;
        if read == 0 {
            break;
        }
        len += read;
    }
    Ok(Signature::of(&head[..len]))
}

type Chunks = Pin<Box<dyn Stream<Item = io::Result<Vec<u8>>> + Send>>;

/// The bytes of `file`, chunk by chunk.
fn chunks(file: tokio::fs::File) -> Chunks {
    Box::pin(futures_util::stream::unfold(file, |mut file| async move {
        let mut chunk = vec![0_u8; CHUNK];
        match file.read(&mut chunk).await {
            Ok(0) => None,
            Ok(read) => {
                chunk.truncate(read);
                Some((Ok(chunk), file))
            }
            Err(error) => Some((Err(error), file)),
        }
    }))
}

/// The hash and length of the bytes of `file`.
async fn hash(file: tokio::fs::File) -> io::Result<(BlobHash, u64)> {
    let mut hasher = Sha256::new();
    let mut length: u64 = 0;
    let mut bytes = chunks(file);
    while let Some(chunk) = bytes.next().await {
        let chunk = chunk?;
        length = length.saturating_add(chunk.len() as u64);
        hasher.update(&chunk);
    }
    Ok((BlobHash::finish(hasher), length))
}

/// The content of the GIF file at `path`, of `size` bytes; otherwise what
/// becomes of it: refused if it is not a GIF, changed if its size changed.
pub(crate) async fn content(
    path: &Path,
    size: u64,
) -> Result<Result<BlobHash, Outcome>, ImportError> {
    let mut file = open(path).await.map_err(ImportError::Source)?;
    if signature(&mut file).await.map_err(ImportError::Source)? != Signature::Gif {
        return Ok(Err(Outcome::Out(Out::Refused(Refusal::NotAGif))));
    }
    let file = open(path).await.map_err(ImportError::Source)?;
    let (hash, length) = hash(file).await.map_err(ImportError::Source)?;
    Ok(if length == size {
        Ok(hash)
    } else {
        Err(Outcome::Changed)
    })
}

/// Copies the file at `path`, of `size` bytes, into a new content, not yet
/// committed; `None` if it is no longer the content `hash`.
async fn copy(
    context: &Context,
    path: &Path,
    size: u64,
    hash: &BlobHash,
) -> Result<Option<Writer>, ImportError> {
    let file = open(path).await.map_err(ImportError::Source)?;
    let stop = std::future::pending::<()>();
    let delay = context.files.idle_timeout;
    match receive(&context.files.blobs, chunks(file), size, stop, delay).await {
        Ok((writer, copied, _)) if copied == *hash => Ok(Some(writer)),
        Ok(_) | Err(ReceiveError::TooLong | ReceiveError::TooShort) => Ok(None),
        Err(
            error @ (ReceiveError::Silent
            | ReceiveError::Stopped
            | ReceiveError::Body(_)
            | ReceiveError::Store(_)),
        ) => Err(error.into()),
    }
}

/// Imports the file `found` of the folder `root`, of content `hash` (read
/// by `content`), its thumbnail being `thumbnail`.
pub(crate) async fn import(
    context: &Context,
    (root, found): (&Path, &Found),
    hash: BlobHash,
    thumbnail: &Placeholder,
) -> Result<Outcome, ImportError> {
    let path = root.join(&found.relative);
    let sizes = (found.size, thumbnail.size());
    let asked = hash.clone();
    let foreseen = context
        .database
        .call(move |db| store::foresee(db, &asked, sizes))
        .await??;
    if let Some(out) = foreseen {
        return Ok(Outcome::Out(out));
    }
    let (Ok(size), Some(writer)) = (
        FileSize::new(found.size),
        copy(context, &path, found.size, &hash).await?,
    ) else {
        return Ok(Outcome::Changed);
    };
    let name = library_name(&found.relative).ok_or(ImportError::Name)?;
    let dropped = Dropped {
        entry: GifEntry {
            name: name.clone(),
            file: hash.clone(),
            thumbnail: thumbnail.hash.clone(),
            size,
            width: thumbnail.side,
            height: thumbnail.side,
        },
        thumbnail_size: thumbnail.size(),
    };
    let written = thumbnail.write(&context.files.blobs).await?;
    let contents = vec![(writer, hash), (written, thumbnail.hash.clone())];
    let admission = place(context, contents, move |db| store::admit(db, &dropped)).await?;
    Ok(match admission {
        Admission::Imported => Outcome::Imported(name),
        Admission::Out(out) => Outcome::Out(out),
    })
}
