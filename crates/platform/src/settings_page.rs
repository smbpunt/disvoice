//! Pages of the system's settings, opened for the user (F348, F449).

/// Program that opens a page by its address.
#[cfg(target_os = "macos")]
const OPENER: &str = "open";
#[cfg(windows)]
const OPENER: &str = "explorer.exe";

/// Opens the page `page`, on a thread of its own: the command is waited for
/// there, never by the caller.
pub(crate) fn open(page: &'static str) {
    let started = std::thread::Builder::new()
        .name("disvoice-settings".into())
        .spawn(move || std::process::Command::new(OPENER).arg(page).status());
    if let Err(error) = started {
        tracing::warn!("system settings not opened: {error}");
    }
}
