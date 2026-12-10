//! Registration of the `disvoice://` scheme under `HKEY_CURRENT_USER`, at each
//! launch, without rewriting anything or notifying the explorer if nothing
//! changed.

use std::os::windows::ffi::OsStrExt;

use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegGetValueW, RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::{HSTRING, PCWSTR};

use super::system;
use crate::url::UrlError;

/// Scheme key, under `HKEY_CURRENT_USER`.
const KEY: &str = "Software\\Classes\\disvoice";

/// UTF-16 text, without a trailing zero.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Registers `disvoice://` for this executable. The command puts `--` before
/// the link: whatever it contains, it is never read as an option.
/// The executable's path is taken as is in UTF-16 (even non-
/// Unicode). The explorer is notified only if a value changed.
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
        // SAFETY: parameterless notification of the associations change.
        unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
    }
    Ok(())
}

/// Writes a text value under `HKEY_CURRENT_USER` if it differs from
/// the one in place; `true` if it was written.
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
    // SAFETY: user key created or opened, then closed; zero-terminated
    // UTF-16 strings alive during the calls.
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

/// Text value in place (bytes, trailing zero included), if it fits in
/// `expected` bytes; `None` if absent or longer.
fn current_value(subkey: &HSTRING, name: PCWSTR, expected: usize) -> Option<Vec<u8>> {
    let mut buffer = vec![0u8; expected];
    let mut size = u32::try_from(buffer.len()).ok()?;
    // SAFETY: buffer of `size` bytes valid during the call; the system
    // writes at most `size` bytes and returns the size read.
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
