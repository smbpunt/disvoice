//! Limits of an upload, in pure logic, checked in the transaction that
//! reserves it (F233, F234): size of the file, then the number of uploads
//! pending for the session. The adjustable quotas (F259) come with T80.

use disvoice_protocol::{ErrorCode, FileLimits, FileSize, MAX_PENDING_UPLOADS};

/// Upload refused by a limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LimitRefusal {
    /// The file is above the maximum size.
    TooLarge(FileLimits),
    /// The session already has `MAX_PENDING_UPLOADS` uploads pending.
    TooManyUploads,
}

impl From<LimitRefusal> for ErrorCode {
    fn from(refusal: LimitRefusal) -> Self {
        match refusal {
            LimitRefusal::TooLarge(limits) => ErrorCode::FileTooLarge {
                max_bytes: limits.max_file_bytes,
            },
            LimitRefusal::TooManyUploads => ErrorCode::TooManyUploads,
        }
    }
}

/// Accepts a file of `size` from a session that has `pending` uploads
/// pending, under `limits`.
pub(crate) fn check(
    size: FileSize,
    pending: usize,
    limits: FileLimits,
) -> Result<(), LimitRefusal> {
    if size.get() > limits.max_file_bytes.get() {
        return Err(LimitRefusal::TooLarge(limits));
    }
    if pending >= MAX_PENDING_UPLOADS {
        return Err(LimitRefusal::TooManyUploads);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::DEFAULT_MAX_FILE_BYTES;

    use super::*;

    fn size(bytes: u64) -> FileSize {
        FileSize::new(bytes).unwrap()
    }

    /// F234: 10 MiB accepted, one byte more refused, with the limit.
    #[test]
    fn the_default_size_is_10_mib() {
        let limits = FileLimits::default();
        assert_eq!(check(size(DEFAULT_MAX_FILE_BYTES), 0, limits), Ok(()));
        let refused = check(size(DEFAULT_MAX_FILE_BYTES + 1), 0, limits).unwrap_err();
        assert_eq!(
            ErrorCode::from(refused),
            ErrorCode::FileTooLarge {
                max_bytes: limits.max_file_bytes
            }
        );
    }

    #[test]
    fn the_tenth_pending_upload_is_the_last() {
        let limits = FileLimits::default();
        assert_eq!(check(size(1), MAX_PENDING_UPLOADS - 1, limits), Ok(()));
        let refused = check(size(1), MAX_PENDING_UPLOADS, limits);
        assert_eq!(refused, Err(LimitRefusal::TooManyUploads));
    }
}
