//! System picker (`SCContentSharingPicker`, macOS 14): a screen or
//! a window. It does not ask for the "Screen Recording"
//! permission: the user's choice counts as consent for this source. No
//! other way of listing or choosing a source may be used on macOS (F449;
//! `tests/no_screen_recording.rs` watches over it).
//!
//! It opens on the screens or on the windows (F448), as often as wanted,
//! a share running or not: a choice only gives a new filter, the streams
//! already open are not touched (F456). Shown again before its answer, it
//! first cancels the previous request (done by `screencapturekit`).
//! Nothing is captured until the chosen source is started.

use std::sync::Arc;

use disvoice_protocol::ShareSource;
use objc2_foundation::NSBundle;
use screencapturekit::content_sharing_picker::{
    SCContentSharingPicker, SCContentSharingPickerConfiguration, SCContentSharingPickerMode,
    SCPickerOutcome, SCPickerResult,
};
use screencapturekit::error::SCError;
use screencapturekit::stream::SCShareableContentStyle;

use super::capture::{MacScreen, Selection};
use super::share_audio::MacShareAudio;
use crate::share::{PickDone, PickedShare, ShareError};

/// Shows the picker on the screens, on the windows, or on both (`None`);
/// `done` receives the choice from a system thread.
pub(crate) fn show(kind: Option<ShareSource>, done: PickDone) {
    // Absent outside an application bundle (`cargo run`).
    let own_bundle = NSBundle::mainBundle().bundleIdentifier();
    let own_bundle = own_bundle.map(|name| name.to_string());
    let config = match configuration(kind, own_bundle.as_deref()) {
        Ok(config) => config,
        Err(error) => return done(Err(picker_error(error))),
    };
    let answer = move |outcome| {
        done(match outcome {
            SCPickerOutcome::Picked(result) => Ok(picked(&result)),
            SCPickerOutcome::Cancelled => Err(ShareError::Cancelled),
            SCPickerOutcome::Error(error) => Err(picker_error(error)),
        });
    };
    let style = match kind {
        None => return SCContentSharingPicker::show(&config, answer),
        Some(ShareSource::Screen | ShareSource::Unknown) => SCShareableContentStyle::Display,
        Some(ShareSource::Window) => SCShareableContentStyle::Window,
    };
    SCContentSharingPicker::show_using_style(&config, style, answer);
}

/// What the picker offers: one screen or one window, according to `kind`,
/// without the windows of the application `own_bundle` (F451). Nothing is
/// excluded when only screens are offered: a shared screen shows Disvoice
/// if it is there.
fn configuration(
    kind: Option<ShareSource>,
    own_bundle: Option<&str>,
) -> Result<SCContentSharingPickerConfiguration, SCError> {
    use SCContentSharingPickerMode::{SingleDisplay, SingleWindow};
    let mut config = SCContentSharingPickerConfiguration::new()?;
    let modes: &[_] = match kind {
        None => &[SingleDisplay, SingleWindow],
        Some(ShareSource::Screen | ShareSource::Unknown) => &[SingleDisplay],
        Some(ShareSource::Window) => &[SingleWindow],
    };
    config.set_allowed_picker_modes(modes);
    if let Some(bundle) = own_bundle.filter(|_| kind != Some(ShareSource::Screen))
        && let Err(error) = config.set_excluded_bundle_ids(&[bundle])
    {
        tracing::warn!("Disvoice stays in the system picker: {error}");
    }
    Ok(config)
}

/// Failure of the picker itself.
fn picker_error(error: impl std::fmt::Display) -> ShareError {
    ShareError::System(format!("sélecteur : {error}"))
}

/// The image and sound of the chosen source, which share its filter.
fn picked(result: &SCPickerResult) -> PickedShare {
    let filter = result.filter();
    // Style read from the filter (macOS 14); if it is unreadable, the presence
    // of a window in the choice decides.
    let kind = match filter.style() {
        Ok(style) => kind_of(style),
        Err(error) => {
            tracing::debug!("unreadable filter style: {error}");
            if result.windows().is_empty() {
                ShareSource::Screen
            } else {
                ShareSource::Window
            }
        }
    };
    let selection = Arc::new(Selection {
        filter,
        kind,
        pixel_size: result.pixel_size(),
    });
    PickedShare {
        video: Box::new(MacScreen::new(Arc::clone(&selection))),
        audio: Some(Box::new(MacShareAudio::new(selection))),
    }
}

/// Kind of source announced to others for a filter style. The picker
/// only offers a screen or a window: everything that is not a window
/// is treated as a screen.
fn kind_of(style: SCShareableContentStyle) -> ShareSource {
    match style {
        SCShareableContentStyle::Window => ShareSource::Window,
        SCShareableContentStyle::Display
        | SCShareableContentStyle::Application
        | SCShareableContentStyle::None => ShareSource::Screen,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F448, F451: one screen or one window, without Disvoice. Building the
    /// configuration shows nothing and asks for nothing.
    #[test]
    fn the_picker_offers_the_asked_kind_without_disvoice() {
        use SCContentSharingPickerMode::{SingleDisplay, SingleWindow};
        if !SCContentSharingPicker::is_available() {
            eprintln!("TEST SKIPPED: no system picker before macOS 14");
            return;
        }
        let own = "io.example.disvoice";
        let cases: [(_, &[_], &[&str]); 3] = [
            (Some(ShareSource::Screen), &[SingleDisplay], &[]),
            (Some(ShareSource::Window), &[SingleWindow], &[own]),
            (None, &[SingleWindow, SingleDisplay], &[own]),
        ];
        for (kind, modes, excluded) in cases {
            let config = configuration(kind, Some(own)).unwrap();
            assert_eq!(config.allowed_picker_modes(), modes, "{kind:?}");
            assert_eq!(config.excluded_bundle_ids(), excluded, "{kind:?}");
        }
        let unbundled = configuration(Some(ShareSource::Window), None).unwrap();
        assert!(unbundled.excluded_bundle_ids().is_empty());
    }

    #[test]
    fn a_window_filter_is_announced_as_a_window() {
        assert_eq!(
            kind_of(SCShareableContentStyle::Window),
            ShareSource::Window
        );
        assert_eq!(
            kind_of(SCShareableContentStyle::Display),
            ShareSource::Screen
        );
        assert_eq!(kind_of(SCShareableContentStyle::None), ShareSource::Screen);
    }
}
