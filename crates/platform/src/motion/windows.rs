//! Animations inside the windows, as Windows is set. Compiled and tested by
//! the CI only.

use ::windows::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
};
use ::windows::core::BOOL;
use disvoice_client_core::desktop::{MotionPreference, MotionSetting};

/// Reading of `SPI_GETCLIENTAREAANIMATION`.
pub(super) struct ClientAreaAnimation;

/// Whether the windows are animated; an error if the system does not say.
fn animated() -> ::windows::core::Result<bool> {
    let mut animated = BOOL::default();
    // SAFETY: this action writes one `BOOL` through the pointer, valid for
    // the whole call and not kept after it; it changes no setting. Callable
    // from any thread.
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut animated).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    }?;
    Ok(animated.as_bool())
}

/// The setting from what Windows says of its animations.
fn motion_of(animated: ::windows::core::Result<bool>) -> MotionPreference {
    match animated {
        Ok(true) => MotionPreference::Full,
        Ok(false) => MotionPreference::Reduced,
        Err(error) => {
            tracing::warn!("animation setting not read: {error}");
            MotionPreference::Full
        }
    }
}

impl MotionSetting for ClientAreaAnimation {
    fn read(&self) -> MotionPreference {
        motion_of(animated())
    }
}

#[cfg(test)]
mod tests {
    use ::windows::core::Error;

    use super::*;

    /// F497: animations off ask for fewer of them; on, or unreadable, they
    /// play as usual.
    #[test]
    fn the_animations_of_windows_give_the_setting() {
        assert_eq!(motion_of(Ok(true)), MotionPreference::Full);
        assert_eq!(motion_of(Ok(false)), MotionPreference::Reduced);
        assert_eq!(motion_of(Err(Error::empty())), MotionPreference::Full);
    }

    /// The system answers, whatever its setting.
    #[test]
    fn the_setting_of_this_windows_is_read() {
        assert!(animated().is_ok());
    }
}
