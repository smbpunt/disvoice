//! Launch at session start (F355): the registration of the client, read
//! and changed on the system itself, so that the box follows a change
//! made in the system's settings; and whether this run was started by
//! the session.
//!
//! - macOS 13 and later: `SMAppService.mainApp` (T116: registered in
//!   70 ms, removed in 30 ms; needs the application bundle). A run started
//!   by the session is told by the launch Apple event ("launched as login
//!   item"), read while the application finishes launching.
//! - Windows: the `Disvoice` value of the session's `Run` key, the client's
//!   path followed by [`ARGUMENT`], which tells a run started by the
//!   session.
//! - Other systems, macOS before 13 or outside a bundle: unavailable, the
//!   box greyed (F129 extended).
//!
//! The calls take tens of milliseconds: the engine makes them outside its
//! task.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(not(any(target_os = "macos", windows)))]
mod unavailable;
#[cfg(windows)]
mod windows;

use std::sync::Arc;

use disvoice_client_core::desktop::{Autostart, LaunchOrigin};

/// Argument of the client registered in the `Run` key under Windows: the
/// run was started by the session.
pub const ARGUMENT: &str = "--autostart";

/// The `Run` key's command for the client at `exe`: the path quoted (it
/// may hold spaces), then [`ARGUMENT`].
#[cfg(any(windows, test))]
fn run_command(exe: &std::path::Path) -> String {
    format!("\"{}\" {ARGUMENT}", exe.display())
}

/// Whether Explorer's mark of the `Run` value says it is turned off in the
/// system's settings: its first byte is odd (2 on, 3 off). No mark: not
/// turned off.
#[cfg(any(windows, test))]
fn marked_off(mark: &[u8]) -> bool {
    mark.first().is_some_and(|first| first % 2 == 1)
}

/// The registration of this system.
pub fn system() -> Arc<dyn Autostart> {
    #[cfg(target_os = "macos")]
    {
        Arc::new(macos::LoginItem)
    }
    #[cfg(windows)]
    {
        Arc::new(windows::RunKey)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        Arc::new(unavailable::Unavailable)
    }
}

/// How this run was started. Under Windows, `autostart_argument` says
/// whether [`ARGUMENT`] was given; on macOS, to call on the main thread
/// while the application finishes launching (GPUI's `run` callback), the
/// only moment the launch event can be read.
pub fn launch_origin(autostart_argument: bool) -> LaunchOrigin {
    #[cfg(target_os = "macos")]
    let session = {
        let _ = autostart_argument;
        macos::launched_at_login()
    };
    #[cfg(not(target_os = "macos"))]
    let session = autostart_argument;
    if session {
        LaunchOrigin::Session
    } else {
        LaunchOrigin::User
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    /// F355: the path quoted, spaces kept, then the argument that tells a
    /// run started by the session.
    #[test]
    fn the_run_command_quotes_the_path_and_ends_with_the_argument() {
        let path = Path::new("C:/Program Files/Disvoice/disvoice.exe");
        assert_eq!(
            run_command(path),
            "\"C:/Program Files/Disvoice/disvoice.exe\" --autostart"
        );
    }

    /// F355: Explorer's mark, 2 on and 3 off; none, not turned off.
    #[test]
    fn explorer_marks_the_value_off_with_an_odd_first_byte() {
        assert!(!marked_off(&[]));
        assert!(!marked_off(&[2, 0, 0, 0]));
        assert!(marked_off(&[3, 0, 0, 0]));
    }
}
