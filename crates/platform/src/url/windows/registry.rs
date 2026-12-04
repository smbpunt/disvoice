//! Inscription du schéma `disvoice://` sous `HKEY_CURRENT_USER`, à chaque
//! lancement, sans rien réécrire ni prévenir l'explorateur si rien n'a
//! changé.

use std::os::windows::ffi::OsStrExt;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, PCWSTR};

use super::system;
use crate::url::UrlError;

/// Clé du schéma, sous `HKEY_CURRENT_USER`.
const KEY: &str = "Software\\Classes\\disvoice";

/// Texte en UTF-16, sans zéro final.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Inscrit `disvoice://` pour cet exécutable. La commande met `--` avant
/// le lien : quoi qu'il contienne, il n'est jamais lu comme une option.
/// Le chemin de l'exécutable est repris tel quel en UTF-16 (même non
/// Unicode). L'explorateur n'est prévenu que si une valeur a changé.
pub(in crate::url) fn register_scheme() -> Result<(), UrlError> {
    let exe: Vec<u16> = std::env::current_exe()
        .map_err(system)?
        .as_os_str()
        .encode_wide()
        .collect();
    let quoted = [wide("\""), exe, wide("\"")].concat();
    let icon = [quoted.clone(), wide(",0")].concat();
    let command = [quoted, wide(" -- \"%1\"")].concat();
    let mut changed = set_string(KEY, None, &wide("URL:Disvoice"))?;
    changed |= set_string(KEY, Some("URL Protocol"), &[])?;
    changed |= set_string(&format!("{KEY}\\DefaultIcon"), None, &icon)?;
    changed |= set_string(&format!("{KEY}\\shell\\open\\command"), None, &command)?;
    if changed {
        // SAFETY: notification sans paramètre du changement d'associations.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
    Ok(())
}

/// Écrit une valeur texte sous `HKEY_CURRENT_USER` si elle diffère de
/// celle en place ; `true` si elle a été écrite.
fn set_string(subkey: &str, name: Option<&str>, value: &[u16]) -> Result<bool, UrlError> {
    let subkey = HSTRING::from(subkey);
    let name = name.map(HSTRING::from);
    let name = name
        .as_ref()
        .map_or(PCWSTR::null(), |name| PCWSTR(name.as_ptr()));
    let data: Vec<u8> = value
        .iter()
        .chain(std::iter::once(&0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    if current_value(&subkey, name, data.len()).as_deref() == Some(data.as_slice()) {
        return Ok(false);
    }
    let mut key = HKEY::default();
    // SAFETY: clé de l'utilisateur créée ou ouverte, puis fermée ; chaînes
    // UTF-16 terminées par zéro vivantes pendant les appels.
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &subkey,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
        .ok()
        .map_err(system)?;
        let written = RegSetValueExW(key, name, None, REG_SZ, Some(&data));
        let _ = RegCloseKey(key);
        written.ok().map_err(system)?;
    }
    Ok(true)
}

/// Valeur texte en place (octets, zéro final compris), si elle tient en
/// `expected` octets ; `None` si absente ou plus longue.
fn current_value(subkey: &HSTRING, name: PCWSTR, expected: usize) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; expected];
    let mut size = u32::try_from(buffer.len()).ok()?;
    // SAFETY: tampon de `size` octets valide pendant l'appel ; le système
    // écrit au plus `size` octets et rend la taille lue.
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    read.ok().ok()?;
    buffer.truncate(usize::try_from(size).ok()?);
    Some(buffer)
}
