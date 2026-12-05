//! Touche de push-to-talk et raccourcis globaux (F101, F103, F145) :
//! l'[`InputListener`] de chaque système, en écoute seule (rien n'est
//! jamais avalé), et l'écoute « indisponible » des autres systèmes (F129).

#[cfg(any(target_os = "macos", windows, test))]
mod keymap;
#[cfg(any(target_os = "macos", windows, test))]
mod layer;
#[cfg(target_os = "macos")]
mod macos;
mod unavailable;
#[cfg(windows)]
mod windows;

use disvoice_client_core::InputListener;

/// Écoute globale de la touche et des raccourcis sur ce système ; sur un
/// système sans implémentation (ou si elle ne démarre pas), une écoute
/// qui répond toujours [`disvoice_client_core::InputError::Unavailable`] :
/// le push-to-talk est signalé indisponible et le reste du client marche.
pub fn listener() -> Box<dyn InputListener> {
    #[cfg(target_os = "macos")]
    match macos::MacInput::start() {
        Ok(listener) => return Box::new(listener),
        Err(error) => tracing::warn!("écoute des touches indisponible : {error}"),
    }
    #[cfg(windows)]
    match windows::WindowsInput::start() {
        Ok(listener) => return Box::new(listener),
        Err(error) => tracing::warn!("écoute des touches indisponible : {error}"),
    }
    Box::new(unavailable::Unavailable)
}

/// Adresse des réglages du système où autoriser la lecture des touches
/// (F103) ; `None` là où aucune autorisation n'est demandée.
pub fn permission_settings_url() -> Option<&'static str> {
    if cfg!(target_os = "macos") {
        Some("x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent")
    } else {
        None
    }
}
