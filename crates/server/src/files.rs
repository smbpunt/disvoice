//! Files of the data folder: sensitive files (TLS key), and the files of the
//! messages (F229 to F238): contents stored by SHA-256 (`blob`, `disk`),
//! uploads received while streaming (`receive`), their limits (`quota`),
//! their rules on the database thread (`store`), the WebSocket requests
//! (`requests`), the uploads that new rights cut (`cuts`), the erasing of what
//! nothing references (`lifecycle`), the
//! storage alert (`alert`) and the GIF signature of a file (`signature`).

mod alert;
mod blob;
mod cuts;
mod disk;
mod lifecycle;
#[cfg(test)]
mod memory;
mod quota;
mod receive;
mod requests;
mod signature;
mod store;
mod transfers;

use std::io::Write;
use std::path::Path;

pub(crate) use alert::{current_alert, refresh_alert};
pub(crate) use blob::{BlobHash, BlobStore, BlobWriter};
pub(crate) use cuts::{UploadCuts, erase_freed};
pub(crate) use disk::{DiskBlobs, disk_space};
pub(crate) use lifecycle::{
    Files, Received, SettleError, cancel, collect, complete_part, end_session, expire,
    forget_uploads, place, start,
};
pub(crate) use quota::{
    LimitRefusal, MAX_STORED_QUOTA, TotalQuota, Usage, check_library, check_stored, default_limits,
    fits_total, storable, storable_limits,
};
pub(crate) use receive::{ReceiveError, receive};
pub(crate) use requests::handle;
pub(crate) use signature::{GIF_SIGNATURE_BYTES, SIGNATURE_BYTES, Signature};
pub(crate) use store::{
    BlobIndex, Destination, FileReader, Part, PartRefusal, PendingUpload, StoredBlob, UploadDraft,
    UploadFilter, UploadReader, UploadUse, UploadWriter, UsageReader, readable_file, ready_upload,
    start_part,
};
pub(crate) use transfers::Transfer;

/// Writes a file readable by its owner only (TLS private key).
pub(crate) fn write_private(path: &Path, contents: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    file.write_all(contents)?;
    file.sync_all()
}
