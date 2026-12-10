//! macOS version and the "sharing available or not" rule (F129).
//!
//! macOS 14 is the minimum: `SCContentSharingPicker` (the system
//! picker, which avoids the "Screen Recording" permission) only exists
//! from macOS 14, and the T20 prototype was built and measured
//! with the `macos_14_0` feature of `screencapturekit`. Process sound
//! exclusion (macOS 13) is therefore always available there.

use std::ffi::CStr;

use crate::share::{ShareSupport, UnavailableReason};

/// First macOS version that allows sharing.
const MINIMUM: OsVersion = OsVersion {
    major: 14,
    minor: 0,
};

/// The same, as displayed.
const MINIMUM_LABEL: &str = "macOS 14";

/// macOS version (major, minor).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OsVersion {
    major: u32,
    minor: u32,
}

/// Reads "14.2.1", "15.0" or "26"; `None` if it is not a version.
pub(crate) fn parse(text: &str) -> Option<OsVersion> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = match parts.next() {
        Some(minor) => minor.parse().ok()?,
        None => 0,
    };
    Some(OsVersion { major, minor })
}

/// Is sharing possible with this version? An unreadable version does not
/// offer sharing.
pub(crate) fn support_for(version: Option<OsVersion>) -> ShareSupport {
    match version {
        Some(version) if version >= MINIMUM => ShareSupport::Available,
        Some(_) => ShareSupport::Unavailable(UnavailableReason::SystemTooOld {
            minimum: MINIMUM_LABEL,
        }),
        None => ShareSupport::Unavailable(UnavailableReason::NotSupported),
    }
}

/// Running system version (`kern.osproductversion`).
pub(crate) fn current() -> Option<OsVersion> {
    parse(&current_text()?)
}

/// Running system version as macOS writes it ("15.2.1"),
/// displayed by "About" (F147).
pub(crate) fn current_text() -> Option<String> {
    let mut buffer = [0u8; 32];
    let mut len = buffer.len();
    // SAFETY: zero-terminated name; `buffer` has `len` writable
    // bytes, and `len` receives the written length (trailing zero included).
    let status = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut len,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let text = CStr::from_bytes_until_nul(buffer.get(..len)?).ok()?;
    Some(text.to_str().ok()?.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_parsed() {
        assert_eq!(
            parse("14.2.1"),
            Some(OsVersion {
                major: 14,
                minor: 2
            })
        );
        assert_eq!(
            parse("26"),
            Some(OsVersion {
                major: 26,
                minor: 0
            })
        );
        assert_eq!(
            parse(" 15.0\n"),
            Some(OsVersion {
                major: 15,
                minor: 0
            })
        );
        assert_eq!(parse(""), None);
        assert_eq!(parse("quatorze"), None);
        assert_eq!(parse("14.x"), None);
    }

    #[test]
    fn sharing_needs_macos_14() {
        let too_old = ShareSupport::Unavailable(UnavailableReason::SystemTooOld {
            minimum: "macOS 14",
        });
        assert_eq!(support_for(parse("13.6.7")), too_old);
        assert_eq!(support_for(parse("12.0")), too_old);
        assert_eq!(support_for(parse("14.0")), ShareSupport::Available);
        assert_eq!(support_for(parse("15.4")), ShareSupport::Available);
        assert_eq!(support_for(parse("27.2")), ShareSupport::Available);
        assert_eq!(
            support_for(None),
            ShareSupport::Unavailable(UnavailableReason::NotSupported)
        );
    }

    #[test]
    fn the_running_system_has_a_readable_version() {
        assert!(current().is_some());
        assert!(current_text().is_some_and(|text| parse(&text).is_some()));
    }
}
