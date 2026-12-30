//! Actions on the picture of the server (F361, F362, F377), for an admin:
//! the dialog opened from the server menu.

use std::path::PathBuf;

use crate::servers::ServerId;

/// Action on the picture of a server.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ServerPhotoIntent {
    /// "Server picture" of the menu of this server: opens the dialog.
    Open(ServerId),
    /// File chosen in the system picker, to prepare (F361).
    Chosen(PathBuf),
    /// Sends the previewed picture (F361).
    Save,
    /// Gives up the previewed picture; nothing is sent.
    CancelPreview,
    /// The trash, pressed twice: `remove_server_photo` (F362).
    Remove,
}
