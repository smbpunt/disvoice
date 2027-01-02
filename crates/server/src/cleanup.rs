//! Cleanups and retention of the storage (F247, F255 to F258): what leaves
//! is decided by one pure function (`plan`), read and removed on the
//! database thread (`store`), then spread to the sessions (`apply`). The
//! admin requests (`requests`), the view of the storage (`report`) and the
//! retention passes (`retention`) all go through it.

mod apply;
mod plan;
mod report;
mod requests;
mod retention;
mod store;

pub(crate) use apply::leaving;
pub(crate) use plan::{Candidate, Page, Reach, direct_retention, is_shorter, retention_days};
pub(crate) use report::{StorageReader, StorageUsage};
pub(crate) use requests::{
    apply_cleanup, fetch_storage, plan_cleanup, publish_limits, set_storage_limits,
};
pub(crate) use retention::{RetentionTask, RetentionTrigger};
pub(crate) use store::{CleanupReader, preview};
