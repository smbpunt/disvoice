//! Backdrop of the window: what the model says of it besides the values of the
//! theme, and what decides whether it moves (F496 to F498, F502).

use super::super::backdrop::{BackdropPicture, BackdropScene, drifts};
use super::super::interface_prefs::FixedBackdrop;
use super::super::model::AppModel;
use super::{AppView, ModalView};

/// Backdrop of the window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackdropView {
    /// "Fixed backdrop" (F498), for every theme.
    pub fixed: FixedBackdrop,
    /// Image of the applied theme, if it has one and once at hand (F502). The
    /// interface draws it only under the veil of that theme.
    pub picture: Option<BackdropPicture>,
}

pub(super) fn view(model: &AppModel) -> BackdropView {
    BackdropView {
        fixed: model.interface.fixed_backdrop,
        picture: model.backdrop_picture(),
    }
}

impl AppView {
    /// What decides whether the backdrop moves (F497), `window_active` as the
    /// interface sees it. The settings and the administration hide the
    /// backdrop: opaque, they take the whole window.
    pub fn backdrop_scene(&self, window_active: bool) -> BackdropScene {
        BackdropScene {
            drifts: drifts(&self.theme.backdrop.blobs),
            window_active,
            hidden: matches!(
                self.modal,
                Some(ModalView::Settings(_) | ModalView::Admin(_))
            ),
            fixed: self.backdrop.fixed,
            motion: self.desktop.motion,
        }
    }
}
