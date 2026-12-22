//! GIF library of the server (F248 to F254): GIFs sent in the channels open
//! to all enter it by themselves (`intake`), the admins import, rename and
//! remove them (`admin`) or drop them in a folder of the server
//! (`deposit`), and the clients list, search and send them through
//! a source of GIFs (`source`), the library of the server (`library`) being
//! the only one. The code that calls the source (`catalog`) knows neither
//! the database, nor the rights, nor the quotas. The library contacts
//! nothing outside the server (only the link previews do, F400).

mod admin;
mod catalog;
mod cursor;
mod deposit;
mod intake;
mod library;
mod requests;
mod rules;
mod source;
#[cfg(test)]
mod test_source;
#[cfg(test)]
mod tests;

pub(crate) use admin::{LibraryAdmin, Presence, Removed};
pub(crate) use catalog::pick;
pub(crate) use cursor::Position;
pub(crate) use deposit::{DepositStore, DepositTask, FOLDER as DROP_FOLDER, RunningDeposit};
pub(crate) use intake::{GifEntry, GifIntake, admit_all, entry_of_upload, gif_name};
pub(crate) use library::{Library, Ranked};
pub(crate) use requests::{fetch, import, library_state, remove, rename, send, set_state};
pub(crate) use rules::{LibraryRefusal, admit_import, require_enabled};
pub(crate) use source::GifContent;
