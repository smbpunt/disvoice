//! T116 prototype (V1.8): notification area icon, hidden window, Dock or
//! taskbar badge, login item. Throwaway code: only its measures go into
//! `docs/v1.8/decisions.md`.
//!
//! ```text
//! cargo run -p disvoice-client --example tray_probe             # (a) to (d)
//! cargo run -p disvoice-client --example tray_probe -- --login-item  # (e)
//! ```
//!
//! (e) needs a signed bundle on macOS: `crates/client/examples/tray_probe/bundle.sh`.
//! No input is simulated: the close is requested through the message the
//! close button itself sends (`windowShouldClose:` to the window delegate on
//! macOS, `WM_CLOSE` on Windows), and the reopening runs the code the icon
//! click and the Dock click will run.

#[cfg(any(target_os = "macos", windows))]
mod probe;
#[cfg(any(target_os = "macos", windows))]
#[cfg_attr(target_os = "macos", path = "macos.rs")]
#[cfg_attr(windows, path = "windows.rs")]
mod sys;

fn main() {
    #[cfg(any(target_os = "macos", windows))]
    probe::main();
    #[cfg(not(any(target_os = "macos", windows)))]
    eprintln!("tray_probe: macOS and Windows only");
}
