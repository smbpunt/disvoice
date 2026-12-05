//! Version de Windows et ce qu'elle permet (règles pures, F129, F122) :
//! partager demande Windows.Graphics.Capture (Windows 10 1903) ; le son
//! d'une application demande le bouclage WASAPI par processus
//! (`AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK`, build 20348 : Windows 11
//! et Windows Server 2022). Sous Windows 10, le partage part donc sans son.

/// Première build où le partage est possible (Windows 10 1903).
pub(super) const CAPTURE_MIN_BUILD: u32 = 18_362;

/// Première version où le partage est possible, telle qu'on l'affiche.
pub(super) const CAPTURE_MIN_LABEL: &str = "Windows 10 (1903)";

/// Première build qui a le bouclage audio par processus.
pub(super) const PROCESS_LOOPBACK_MIN_BUILD: u32 = 20_348;

/// Capture de l'image possible sur cette build ? Une build inconnue est
/// laissée à l'essai (la capture dira elle-même si elle est absente).
pub(super) fn capture_allowed(build: Option<u32>) -> bool {
    build.is_none_or(|build| build >= CAPTURE_MIN_BUILD)
}

/// Son d'une application (bouclage par processus) possible sur cette
/// build ? Une build inconnue est laissée à l'essai : un échec au
/// démarrage fait partir le partage sans son.
pub(super) fn app_audio_allowed(build: Option<u32>) -> bool {
    build.is_none_or(|build| build >= PROCESS_LOOPBACK_MIN_BUILD)
}

/// Première build de Windows 11.
const WINDOWS_11_BUILD: u32 = 22_000;

/// Version affichée par « À propos » (F147) : « 11 (26100) » ou
/// « 10 (19045) », d'après la build (le nom de produit du registre dit
/// « Windows 10 » même sous Windows 11).
pub(super) fn label(build: u32) -> String {
    let major = if build >= WINDOWS_11_BUILD { 11 } else { 10 };
    format!("{major} ({build})")
}

/// Build lue dans le registre (`CurrentBuildNumber`, texte décimal).
pub(super) fn parse_build(text: &str) -> Option<u32> {
    text.trim_end_matches('\0').trim().parse().ok()
}

/// Build de ce Windows, lue dans
/// `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\CurrentBuildNumber`
/// (`GetVersionEx` ment sans manifeste).
#[cfg(windows)]
pub(super) fn current_build() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    use windows::core::w;

    let mut buffer = [0u16; 32];
    let mut size = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: tampon local de `size` octets, valeur texte (REG_SZ) seulement ;
    // `RegGetValueW` termine la chaîne et met à jour `size`.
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
        // Windows 10 1809 : pas de partage.
        assert!(!capture_allowed(Some(17_763)));
        // Windows 10 1903 et 22H2 : partage sans son.
        assert!(capture_allowed(Some(18_362)));
        assert!(capture_allowed(Some(19_045)));
        assert!(!app_audio_allowed(Some(19_045)));
        // Windows Server 2022, Windows 11 : avec le son.
        assert!(app_audio_allowed(Some(20_348)));
        assert!(app_audio_allowed(Some(22_631)));
        // Build illisible : on essaie.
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
