//! Disposition de clavier active sous macOS : le caractère de chaque code
//! de touche, sans modificateur et avec Maj seule (`UCKeyTranslate`).
//! Lue à chaque écoute, elle donne le code d'une touche caractère dès le
//! premier appui, quels que soient les modificateurs tenus.
//!
//! Les fonctions de sources de saisie (`TIS…`) ne sont permises que sur le
//! fil principal d'une application à interface : appelées d'un autre fil
//! en même temps que lui (GPUI s'en sert à chaque touche), le système
//! arrête l'application. La lecture est donc confiée au fil principal.

use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::Duration;

use dispatch2::DispatchQueue;
use objc2_core_foundation::{CFData, CFRetained, CFType};

use super::super::layer::KeyChars;

/// Codes de touche parcourus (le clavier virtuel de macOS en compte 128).
const CODES: u16 = 128;
/// `kUCKeyActionDown`.
const KEY_DOWN: u16 = 0;
/// `kUCKeyTranslateNoDeadKeysMask` : une touche morte rend son caractère.
const NO_DEAD_KEYS: u32 = 1;
/// État des modificateurs pour `UCKeyTranslate` (`shiftKey >> 8`).
const SHIFT_STATE: u32 = 0x02;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn TISCopyCurrentKeyboardLayoutInputSource() -> *mut c_void;
    fn TISGetInputSourceProperty(source: *mut c_void, key: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    #[allow(clippy::too_many_arguments)]
    fn UCKeyTranslate(
        layout: *const c_void,
        code: u16,
        action: u16,
        modifiers: u32,
        keyboard: u32,
        options: u32,
        dead_key_state: *mut u32,
        max_length: usize,
        length: *mut usize,
        text: *mut u16,
    ) -> i32;
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
}

/// Attente au plus de la lecture par le fil principal.
const MAIN_THREAD_WAIT: Duration = Duration::from_secs(2);

/// Caractères de chaque code de touche sur la disposition active, lus par
/// le fil principal ; vide s'il ne répond pas à temps (aucune boucle
/// d'événements n'y tourne, en test par exemple) ou si la disposition ne
/// se lit pas.
pub(super) fn current() -> Vec<KeyChars> {
    let (answer, reply) = mpsc::channel();
    DispatchQueue::main().exec_async(move || {
        // Plus personne n'attend après le délai : la réponse se perd.
        let _ = answer.send(read());
    });
    reply.recv_timeout(MAIN_THREAD_WAIT).unwrap_or_default()
}

/// Lecture de la disposition, sur le fil principal seulement ; vide si
/// elle ne se lit pas (source de saisie sans disposition Unicode).
fn read() -> Vec<KeyChars> {
    // SAFETY: fonction sans argument ; le résultat, possédé (règle
    // « Copy »), est repris par `CFRetained`, qui le libère.
    let source = NonNull::new(unsafe { TISCopyCurrentKeyboardLayoutInputSource() });
    let Some(source) = source else {
        return Vec::new();
    };
    // SAFETY: pointeur non nul rendu possédé par le système.
    let source: CFRetained<CFType> = unsafe { CFRetained::from_raw(source.cast()) };
    let raw: *const CFType = &*source;
    // SAFETY: source valide tant que `source` vit ; la clé est une
    // constante du système. Le résultat n'est pas possédé (règle « Get »)
    // et vit aussi longtemps que la source.
    let data = unsafe {
        TISGetInputSourceProperty(raw.cast_mut().cast(), kTISPropertyUnicodeKeyLayoutData)
    };
    // SAFETY: la propriété « disposition Unicode » est un `CFData`, valide
    // tant que la source vit (jusqu'à la fin de cette fonction).
    let Some(data) = (unsafe { data.cast::<CFData>().as_ref() }) else {
        return Vec::new();
    };
    // SAFETY: fonction sans argument.
    let keyboard = u32::from(unsafe { LMGetKbdType() });
    let layout = data.byte_ptr().cast::<c_void>();
    (0..CODES)
        .map(|code| KeyChars {
            code,
            base: translate(layout, keyboard, code, 0),
            shifted: translate(layout, keyboard, code, SHIFT_STATE),
        })
        .collect()
}

/// Caractère produit par un code de touche avec ces modificateurs ; `None`
/// s'il n'y en a pas, ou plusieurs.
fn translate(layout: *const c_void, keyboard: u32, code: u16, modifiers: u32) -> Option<char> {
    let mut units = [0u16; 4];
    let mut length = 0usize;
    let mut dead = 0u32;
    // SAFETY: `layout` pointe sur la disposition Unicode, valide pendant
    // l'appel ; tampon de 4 unités UTF-16 et longueurs valides ; le
    // système écrit au plus `units.len()` unités.
    let status = unsafe {
        UCKeyTranslate(
            layout,
            code,
            KEY_DOWN,
            modifiers,
            keyboard,
            NO_DEAD_KEYS,
            &mut dead,
            units.len(),
            &mut length,
            units.as_mut_ptr(),
        )
    };
    if status != 0 {
        return None;
    }
    let mut chars = char::decode_utf16(units[..length.min(units.len())].iter().copied());
    let single = chars.next()?.ok()?;
    (chars.next().is_none() && !single.is_control()).then_some(single)
}
