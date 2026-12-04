//! Sélecteur du système (`SCContentSharingPicker`, macOS 14) : un écran ou
//! une fenêtre. Il ne demande pas l'autorisation « Enregistrement de
//! l'écran » : le choix de l'utilisateur vaut accord pour cette source.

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

/// Montre le sélecteur ; `done` reçoit le choix depuis un fil du système.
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

/// L'image et le son de la source choisie, qui partagent son filtre.
fn picked(result: &SCPickerResult) -> PickedShare {
    let filter = result.filter();
    // Style lu sur le filtre (macOS 14) ; s'il est illisible, la présence
    // d'une fenêtre dans le choix tranche.
    let kind = match filter.style() {
        Ok(style) => kind_of(style),
        Err(error) => {
            tracing::debug!("style du filtre illisible : {error}");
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

/// Genre de source annoncé aux autres pour un style de filtre. Le sélecteur
/// n'offre qu'un écran ou une fenêtre : tout ce qui n'est pas une fenêtre
/// est traité comme un écran.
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
