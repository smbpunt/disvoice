//! Drop folder of the GIF library (F274): `<data>/gifs/`, created at
//! startup and swept periodically (`task`), sub-folders included. A GIF
//! found there enters the library through the import of the admins, under
//! its file name preceded by its sub-folders, without a client. The file
//! stays in the folder; the library remembers its content, so that it is
//! not imported twice and that a GIF removed by an admin does not come back.
//! What enters and what is left out is decided in pure logic (`rules`); the
//! walk (`scan`), the copy (`import`) and the database (`store`) are thin
//! layers around it.

mod import;
mod placeholder;
mod rules;
mod scan;
mod store;
mod task;
#[cfg(test)]
mod tests;

pub(crate) use store::DepositStore;
pub(crate) use task::{DepositTask, RunningDeposit};

/// Name of the drop folder, in the data folder.
pub(crate) const FOLDER: &str = "gifs";
