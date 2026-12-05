//! Version de macOS et règle « partage disponible ou non » (F129).
//!
//! macOS 14 est le minimum : `SCContentSharingPicker` (le sélecteur du
//! système, qui évite l'autorisation « Enregistrement de l'écran ») n'existe
//! qu'à partir de macOS 14, et le prototype T20 a été construit et mesuré
//! avec la feature `macos_14_0` de `screencapturekit`. L'exclusion du son du
//! processus (macOS 13) y est donc toujours disponible.

use std::ffi::CStr;

use crate::share::{ShareSupport, UnavailableReason};

/// Première version de macOS qui permet de partager.
const MINIMUM: OsVersion = OsVersion {
    major: 14,
    minor: 0,
};

/// La même, telle qu'on l'affiche.
const MINIMUM_LABEL: &str = "macOS 14";

/// Version de macOS (majeure, mineure).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OsVersion {
    major: u32,
    minor: u32,
}

/// Lit « 14.2.1 », « 15.0 » ou « 26 » ; `None` si ce n'est pas une version.
pub(crate) fn parse(text: &str) -> Option<OsVersion> {
    let mut parts = text.trim().split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = match parts.next() {
        Some(minor) => minor.parse().ok()?,
        None => 0,
    };
    Some(OsVersion { major, minor })
}

/// Partager est-il possible avec cette version ? Une version illisible ne
/// propose pas le partage.
pub(crate) fn support_for(version: Option<OsVersion>) -> ShareSupport {
    match version {
        Some(version) if version >= MINIMUM => ShareSupport::Available,
        Some(_) => ShareSupport::Unavailable(UnavailableReason::SystemTooOld {
            minimum: MINIMUM_LABEL,
        }),
        None => ShareSupport::Unavailable(UnavailableReason::NotSupported),
    }
}

/// Version du système en cours (`kern.osproductversion`).
pub(crate) fn current() -> Option<OsVersion> {
    parse(&current_text()?)
}

/// Version du système en cours telle que macOS l'écrit (« 15.2.1 »),
/// affichée par « À propos » (F147).
pub(crate) fn current_text() -> Option<String> {
    let mut buffer = [0u8; 32];
    let mut len = buffer.len();
    // SAFETY: nom terminé par un zéro ; `buffer` fait `len` octets
    // inscriptibles, et `len` reçoit la longueur écrite (zéro final compris).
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
