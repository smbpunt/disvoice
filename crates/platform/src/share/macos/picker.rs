//! System picker (`SCContentSharingPicker`, macOS 14): a screen or
//! a window. It does not ask for the "Screen Recording"
//! permission: the user's choice counts as consent for this source.

use std::sync::Arc;

use disvoice_protocol::ShareSource;
use screencapturekit::content_sharing_picker::{
    SCContentSharingPicker, SCContentSharingPickerConfiguration, SCContentSharingPickerMode,
    SCPickerOutcome, SCPickerResult,
};
use screencapturekit::stream::SCShareableContentStyle;

use super::capture::{MacScreen, Selection};
use super::share_audio::MacShareAudio;
use crate::share::{PickDone, PickedShare, ShareError};

/// Shows the picker; `done` receives the choice from a system thread.
pub(crate) fn show(done: PickDone) {
    let mut config = match SCContentSharingPickerConfiguration::new() {
        Ok(config) => config,
        Err(error) => return done(Err(ShareError::System(format!("sélecteur : {error}")))),
    };
    config.set_allowed_picker_modes(&[
        SCContentSharingPickerMode::SingleDisplay,
        SCContentSharingPickerMode::SingleWindow,
    ]);
    SCContentSharingPicker::show(&config, move |outcome| {
        done(match outcome {
            SCPickerOutcome::Picked(result) => Ok(picked(&result)),
            SCPickerOutcome::Cancelled => Err(ShareError::Cancelled),
            SCPickerOutcome::Error(error) => {
                Err(ShareError::System(format!("sélecteur : {error}")))
            }
        });
    });
}

/// T165 (candidate for T169): opened on the screens or on the windows, without
/// the application `own_bundle`. Can be called while a stream is running.
pub(crate) fn show_kind(kind: ShareSource, own_bundle: &str, done: PickDone) {
    let mut config = match SCContentSharingPickerConfiguration::new() {
        Ok(config) => config,
        Err(error) => return done(Err(ShareError::System(format!("sélecteur : {error}")))),
    };
    let (mode, style) = match kind {
        ShareSource::Screen => (
            SCContentSharingPickerMode::SingleDisplay,
            SCShareableContentStyle::Display,
        ),
        ShareSource::Window => (
            SCContentSharingPickerMode::SingleWindow,
            SCShareableContentStyle::Window,
        ),
    };
    config.set_allowed_picker_modes(&[mode]);
    if let Err(error) = config.set_excluded_bundle_ids(&[own_bundle]) {
        tracing::warn!("bundle not excluded: {error}");
    }
    SCContentSharingPicker::show_using_style(&config, style, move |outcome| {
        done(match outcome {
            SCPickerOutcome::Picked(result) => Ok(picked(&result)),
            SCPickerOutcome::Cancelled => Err(ShareError::Cancelled),
            SCPickerOutcome::Error(error) => {
                Err(ShareError::System(format!("sélecteur : {error}")))
            }
        });
    });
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
