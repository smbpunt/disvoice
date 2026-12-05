//! Où est regardé le partage (F120, F154) : panneau de la fenêtre
//! principale, fenêtre à part, plein écran, et place gardée de la fenêtre
//! à part. L'interface ouvre et ferme ses fenêtres d'après cet état.

use super::super::command::Command;
use super::super::intent::{Intent, ShareIntent, Slider};
use super::super::viewer_window::WindowPlacement;
use super::{AppModel, Watching};

/// Où est regardé le partage. Une seule image décodée, montrée à un seul
/// endroit à la fois.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewerPlace {
    /// Dans le panneau de la fenêtre principale.
    #[default]
    Panel,
    /// Dans sa fenêtre à part : la fenêtre principale n'a plus de panneau,
    /// seulement un rappel.
    Window,
    /// En plein écran, dans une fenêtre à lui ; Échap revient là d'où il
    /// est parti.
    Fullscreen(ViewerOrigin),
}

/// Ce que retrouve le partage en quittant le plein écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerOrigin {
    /// Le panneau de la fenêtre principale.
    Panel,
    /// La fenêtre du partage, restée ouverte derrière le plein écran.
    Window,
}

impl ViewerPlace {
    /// La fenêtre du partage est-elle ouverte (montrant l'image, ou restée
    /// derrière le plein écran) ? La fenêtre principale n'a alors plus de
    /// panneau, mais le rappel.
    pub fn window_open(self) -> bool {
        matches!(self, Self::Window | Self::Fullscreen(ViewerOrigin::Window))
    }

    /// Le plein écran est-il ouvert ?
    pub fn fullscreen(self) -> bool {
        matches!(self, Self::Fullscreen(_))
    }

    /// Place après une action de l'utilisateur sur le partage regardé.
    /// La fenêtre s'ouvre dès la demande ; le plein écran attend l'image.
    fn after(self, action: ShareIntent, watching: Watching) -> Self {
        let viewing = matches!(watching, Watching::Viewing { .. });
        match action {
            ShareIntent::OpenWindow => match self {
                Self::Panel if watching.sharer().is_some() => Self::Window,
                place => place,
            },
            ShareIntent::BringBack => match self {
                Self::Window => Self::Panel,
                // Fenêtre fermée derrière le plein écran : Échap mènera au
                // panneau.
                Self::Fullscreen(ViewerOrigin::Window) => Self::Fullscreen(ViewerOrigin::Panel),
                place => place,
            },
            ShareIntent::ToggleFullscreen => match self {
                Self::Panel if viewing => Self::Fullscreen(ViewerOrigin::Panel),
                Self::Window if viewing => Self::Fullscreen(ViewerOrigin::Window),
                Self::Fullscreen(origin) => origin.into(),
                place => place,
            },
            ShareIntent::ExitFullscreen => match self {
                Self::Fullscreen(origin) => origin.into(),
                place => place,
            },
            ShareIntent::Open
            | ShareIntent::Pick(_)
            | ShareIntent::OpenSystemPicker
            | ShareIntent::ToggleDefinition
            | ShareIntent::ToggleSmoothness
            | ShareIntent::CancelPicker
            | ShareIntent::Stop
            | ShareIntent::Watch(_)
            | ShareIntent::StopWatching
            | ShareIntent::StopOther(_) => self,
        }
    }
}

impl From<ViewerOrigin> for ViewerPlace {
    fn from(origin: ViewerOrigin) -> Self {
        match origin {
            ViewerOrigin::Panel => Self::Panel,
            ViewerOrigin::Window => Self::Window,
        }
    }
}

impl AppModel {
    /// Plein écran, fenêtre à part, « Ramener » (F154).
    pub(super) fn move_viewer(&mut self, action: ShareIntent) {
        self.share.viewer = self.share.viewer.after(action, self.share.watching);
    }

    /// La fenêtre du partage a bougé ou changé de taille : sa place est
    /// retenue, sans écrire ni changer l'écran ; elle sera gardée à la
    /// fermeture de la fenêtre (F154).
    pub(super) fn place_viewer_window(&mut self, placement: WindowPlacement) -> Vec<Command> {
        self.share.window_moved = Some(placement);
        Vec::new()
    }

    /// Fenêtre du partage fermée (« Ramener », par le système, fin de
    /// regard) : sa dernière place est gardée, pour la prochaine ouverture
    /// et le prochain lancement, en une seule écriture.
    pub(super) fn keep_window_place(&mut self) -> Vec<Command> {
        if self.share.viewer.window_open() {
            return Vec::new();
        }
        let Some(placement) = self.share.window_moved.take() else {
            return Vec::new();
        };
        if self.prefs.viewer_window.as_ref() == Some(&placement) {
            return Vec::new();
        }
        self.prefs.viewer_window = Some(placement);
        vec![Command::SaveAudio(Box::new(self.prefs.clone()))]
    }
}

/// Action venue de la fenêtre du partage ou du plein écran : elle passe
/// quoi qu'il soit ouvert dans la fenêtre principale, sans quoi l'état du
/// modèle et les fenêtres ouvertes divergeraient (fenêtre fermée par le
/// système sous une popup, par exemple).
pub(super) fn from_viewer_windows(intent: &Intent) -> bool {
    matches!(
        intent,
        Intent::PlaceViewerWindow(_)
            | Intent::Share(
                ShareIntent::ToggleFullscreen
                    | ShareIntent::ExitFullscreen
                    | ShareIntent::BringBack
                    | ShareIntent::StopWatching
            )
            | Intent::Slide(Slider::ShareVolume, _)
            | Intent::Nudge(Slider::ShareVolume, _)
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use disvoice_protocol::UserId;

    const ALL: [ViewerPlace; 4] = [
        ViewerPlace::Panel,
        ViewerPlace::Window,
        ViewerPlace::Fullscreen(ViewerOrigin::Panel),
        ViewerPlace::Fullscreen(ViewerOrigin::Window),
    ];

    /// Rien de regardé : aucune action ne quitte le panneau.
    #[test]
    fn nothing_moves_without_a_watched_share() {
        for action in [
            ShareIntent::OpenWindow,
            ShareIntent::ToggleFullscreen,
            ShareIntent::BringBack,
        ] {
            assert_eq!(
                ViewerPlace::Panel.after(action, Watching::None),
                ViewerPlace::Panel
            );
        }
    }

    /// Image demandée, pas encore acceptée : la fenêtre s'ouvre, pas le
    /// plein écran.
    #[test]
    fn the_window_opens_before_the_picture_comes() {
        let requested = Watching::Requested {
            sharer: UserId::new(2).unwrap(),
            previous: None,
        };
        let place = ViewerPlace::Panel.after(ShareIntent::OpenWindow, requested);
        assert_eq!(place, ViewerPlace::Window);
        assert_eq!(
            place.after(ShareIntent::ToggleFullscreen, requested),
            ViewerPlace::Window
        );
    }

    #[test]
    fn window_and_fullscreen_flags() {
        let open: Vec<_> = ALL.iter().map(|place| place.window_open()).collect();
        assert_eq!(open, [false, true, false, true]);
        let full: Vec<_> = ALL.iter().map(|place| place.fullscreen()).collect();
        assert_eq!(full, [false, false, true, true]);
    }

    /// Une autre action sur le partage ne déplace pas l'image.
    #[test]
    fn other_actions_keep_the_place() {
        for place in ALL {
            let viewing = Watching::Viewing {
                sharer: UserId::new(2).unwrap(),
            };
            assert_eq!(place.after(ShareIntent::Open, viewing), place);
        }
    }
}
