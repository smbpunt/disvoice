//! Files attached to the draft of the displayed channel (F234, F235).

pub use crate::files::attach::Attachable;
pub use crate::state::draft_files::DraftFileId;

/// User action on the files of the draft.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum FilesIntent {
    /// "Attach", a drop on the chat or a paste: these files join the
    /// draft of the displayed channel, prepared outside the interface task.
    Attach(Vec<Attachable>),
    /// Button removing this file from the draft.
    Remove(DraftFileId),
}
