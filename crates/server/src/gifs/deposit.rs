//! Drop folder of the GIF library (F274): `<data>/gifs/`, created at
//! startup and swept periodically (`task`), sub-folders included. A GIF
//! found there enters the library through the import of the admins, under
//! its file name preceded by its sub-folders, without a client. The file
//! stays in the folder; the library remembers its content, so that it is
//! not imported twice and that a GIF removed by an admin does not come back.
//! Its thumbnail and dimensions come from its first frame (`first_frame`, `preview`),
//! decoded by the code shared with the pictures of the link previews. What enters and what is left out is
//! decided in pure logic (`rules`, `first_frame`, `preview`); the walk (`scan`), the copy
//! (`import`), the decoding on a blocking thread (`thumbnail`) and the
//! database (`store`) are thin layers around it.

mod first_frame;
mod import;
mod preview;
mod rules;
mod scan;
mod store;
mod task;
#[cfg(test)]
mod test_gifs;
#[cfg(test)]
mod tests;
mod thumbnail;

pub(crate) use store::DepositStore;
pub(crate) use task::{DepositTask, RunningDeposit};

/// Name of the drop folder, in the data folder.
pub(crate) const FOLDER: &str = "gifs";
