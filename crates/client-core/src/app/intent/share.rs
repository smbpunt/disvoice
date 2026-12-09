//! Actions du partage d'écran (F117–F124).

use disvoice_protocol::UserId;

/// Action de l'utilisateur sur le partage d'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShareIntent {
    /// « Partager » : ouvre le sélecteur de source (F117).
    Open,
    /// Sélecteur dessiné par le client : partage la source à cette place
    /// de la liste affichée.
    Pick(usize),
    /// Sélecteur du système (macOS) : l'ouvre, une fois la qualité choisie.
    OpenSystemPicker,
    /// Bascule la définition entre 1080p et « Source » (F121).
    ToggleDefinition,
    /// Bascule le rythme entre 30 images par seconde et « Fluide » (F121).
    ToggleSmoothness,
    /// Ferme le sélecteur sans partager.
    CancelPicker,
    /// « Arrêter » : arrête son partage (F124).
    Stop,
    /// « Regarder » ce partage ; remplace celui qu'on regardait (F120).
    Watch(UserId),
    /// Ne regarde plus rien.
    StopWatching,
    /// Arrête le partage d'un autre, pour un admin (F124).
    StopOther(UserId),
    /// Passe le partage regardé en plein écran, ou en revient.
    ToggleFullscreen,
    /// Quitte le plein écran (Échap, fenêtre fermée) : retour à la vue
    /// d'appel ou à la fenêtre du partage.
    ExitFullscreen,
    /// « Ouvrir dans une fenêtre » : le partage regardé passe dans sa
    /// fenêtre à part (F154).
    OpenWindow,
    /// « Ramener », ou fenêtre du partage fermée par le système : le
    /// partage revient dans la vue d'appel, toujours regardé (F154, F185).
    BringBack,
}
