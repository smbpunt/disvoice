//! Windows version and what it allows (pure rules, F129, F122):
//! sharing requires Windows.Graphics.Capture (Windows 10 1903); an
//! application's sound requires per-process WASAPI loopback
//! (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`, build 20348: Windows 11
//! and Windows Server 2022). On Windows 10, sharing therefore starts without sound.

/// First build where sharing is possible (Windows 10 1903).
pub(super) const CAPTURE_MIN_BUILD: u32 = 18_362;

/// First version where sharing is possible, as it is displayed.
pub(super) const CAPTURE_MIN_LABEL: &str = "Windows 10 (1903)";

/// First build that has per-process audio loopback.
pub(super) const PROCESS_LOOPBACK_MIN_BUILD: u32 = 20_348;

/// Frame capture possible on this build? An unknown build is
/// left to a trial (the capture itself will say if it is absent).
pub(super) fn capture_allowed(build: Option<u32>) -> bool {
    build.is_none_or(|build| build >= CAPTURE_MIN_BUILD)
}

/// Application sound (per-process loopback) possible on this
/// build? An unknown build is left to a trial: a failure at
/// startup makes the share start without sound.
pub(super) fn app_audio_allowed(build: Option<u32>) -> bool {
    build.is_none_or(|build| build >= PROCESS_LOOPBACK_MIN_BUILD)
}

/// First Windows 11 build.
const WINDOWS_11_BUILD: u32 = 22_000;

/// Version displayed by "About" (F147): "11 (26100)" or
/// "10 (19045)", from the build (the registry's product name says
/// "Windows 10" even on Windows 11).
pub(super) fn label(build: u32) -> String {
    let major = if build >= WINDOWS_11_BUILD { 11 } else { 10 };
    format!("{major} ({build})")
}

/// Build read from the registry (`CurrentBuildNumber`, decimal text).
pub(super) fn parse_build(text: &str) -> Option<u32> {
    text.trim_end_matches('\0').trim().parse().ok()
}

/// Build of this Windows, read from
/// `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\CurrentBuildNumber`
/// (`GetVersionEx` lies without a manifest).
#[cfg(windows)]
pub(super) fn current_build() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::w;

    let mut buffer = [0u16; 32];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: local buffer of `size` bytes, text value (REG_SZ) only;
    // `RegGetValueW` terminates the string and updates `size`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status.is_err() {
        return None;
    }
    let chars = (size as usize / 2).min(buffer.len());
    parse_build(&String::from_utf16_lossy(&buffer[..chars]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_10_shares_without_sound_and_windows_11_with_it() {
        // Windows 10 1809: no sharing.
        assert!(!capture_allowed(Some(17_763)));
        // Windows 10 1903 and 22H2: sharing without sound.
        assert!(capture_allowed(Some(18_362)));
        assert!(capture_allowed(Some(19_045)));
        assert!(!app_audio_allowed(Some(19_045)));
        // Windows Server 2022, Windows 11: with sound.
        assert!(app_audio_allowed(Some(20_348)));
        assert!(app_audio_allowed(Some(22_631)));
        // Unreadable build: we try.
        assert!(capture_allowed(None));
        assert!(app_audio_allowed(None));
    }

    #[test]
    fn the_version_label_tells_windows_10_from_11() {
        assert_eq!(label(19_045), "10 (19045)");
        assert_eq!(label(22_000), "11 (22000)");
        assert_eq!(label(26_100), "11 (26100)");
    }

    #[test]
    fn the_registry_build_number_is_parsed() {
        assert_eq!(parse_build("19045"), Some(19_045));
        assert_eq!(parse_build("26100\0"), Some(26_100));
        assert_eq!(parse_build(""), None);
        assert_eq!(parse_build("abc"), None);
    }
}
