//! `disvoice://` link (F105): registering the scheme with the system,
//! single client instance, and links received from a second instance.
//!
//! The text of a link is passed on as is: its parsing and validation
//! are done by `disvoice-client-core`, never here.
//!
//! - macOS: the scheme is declared in `Info.plist` (`CFBundleURLTypes`),
//!   the system keeps a single instance and hands the links to GPUI
//!   (`on_open_urls`). Nothing to do at launch.
//! - Windows: GPUI does not pass links on. The client registers under
//!   `HKCU\Software\Classes\disvoice` at each launch; Windows runs
//!   `disvoice.exe -- "<link>"`, and this second instance hands the link to
//!   the first (named mutex, then named pipe) before quitting. One
//!   instance per data folder ([`instance_key`]).
//! - Other systems: unavailable; a pasted link is still accepted (F106).

use std::path::Path;

#[cfg(target_os = "macos")]
mod macos;
mod unavailable;
#[cfg(windows)]
mod windows;

/// Maximum size of a message received from another instance, in bytes.
/// Beyond the length of a link: a longer message arrives truncated
/// to this size and will be refused as too long by the client.
pub const MAX_MESSAGE: usize = 2048;

/// Link or function unavailable on this system.
#[derive(Debug, thiserror::Error)]
pub enum UrlError {
    /// No URL scheme or single instance on this system.
    #[error("disvoice:// links not supported on this system")]
    Unavailable,
    /// System call refused.
    #[error("disvoice:// links: {0}")]
    System(String),
}

/// Role of this process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instance {
    /// First instance: it shows the interface and receives the links
    /// of the following ones.
    Primary,
    /// An instance is already running and received the link (or the order to come to the
    /// foreground): this process must quit.
    Forwarded,
}

/// What another instance passes on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    /// Text of a link, unverified.
    Link(String),
    /// Launch without a link: come to the foreground.
    Activate,
}

/// Key of an instance, derived from the path of its data folder (in
/// UTF-16, as Windows gives it): 16 hexadecimal digits, 64-bit FNV-1a,
/// ASCII letters lowercased (Windows paths are case-insensitive).
/// Two distinct folders give two instances.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn instance_key(path: impl IntoIterator<Item = u16>) -> String {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    let hash = path
        .into_iter()
        .map(|unit| match u8::try_from(unit) {
            Ok(byte) => u16::from(byte.to_ascii_lowercase()),
            Err(_) => unit,
        })
        .flat_map(u16::to_le_bytes)
        .fold(OFFSET, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(PRIME)
        });
    format!("{hash:016x}")
}

/// Registers the `disvoice://` scheme for this program, if the system
/// requires it at launch (Windows).
pub fn register_scheme() -> Result<(), UrlError> {
    #[cfg(target_os = "macos")]
    return macos::register_scheme();
    #[cfg(windows)]
    return windows::register_scheme();
    #[cfg(not(any(target_os = "macos", windows)))]
    unavailable::register_scheme()
}

/// Takes the first-instance role for this data folder, or
/// passes `link` to the one already running. As first instance, `deliver`
/// is called, from another thread, for each link received afterwards from a
/// second instance.
pub fn claim_instance(
    link: Option<&str>,
    data_dir: &Path,
    deliver: impl Fn(Received) + Send + 'static,
) -> Result<Instance, UrlError> {
    #[cfg(target_os = "macos")]
    return macos::claim_instance(link, data_dir, deliver);
    #[cfg(windows)]
    return windows::claim_instance(link, data_dir, deliver);
    #[cfg(not(any(target_os = "macos", windows)))]
    unavailable::claim_instance(link, data_dir, deliver)
}

#[cfg(test)]
mod tests {
    use super::instance_key;

    fn key(path: &str) -> String {
        instance_key(path.encode_utf16())
    }

    /// One folder, one instance: the key follows the folder, case-insensitively.
    #[test]
    fn the_instance_follows_the_data_directory() {
        let alice = key("C:\\Users\\Bob\\disvoice-alice");
        assert_eq!(alice.len(), 16);
        assert!(alice.chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(alice, key("c:\\users\\bob\\DISVOICE-ALICE"));
        assert_ne!(alice, key("C:\\Users\\Bob\\disvoice-bob"));
        assert_ne!(key("C:\\é"), key("C:\\É"));
    }
}
