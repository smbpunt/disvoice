//! Partage d'écran (F117 à F129) : bouton, choix de la source, qualité,
//! indicateur du partage émis, fenêtre du partage regardé, refus et
//! échecs.

use disvoice_protocol::ShareSource;

use super::{Lang, Translated, en, fr};
use crate::media::{ScreenName, UnavailableReason};

/// Libellé court du partage d'écran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShareLabel {
    /// Son propre partage, en clair.
    Own(ShareSource),
    /// My own share, shown in the call (F459).
    OwnTitle(ShareSource),
    /// Partage annoncé, pas encore accepté.
    Announcing,
    /// Source partagée sans son (F122).
    SilentSource,
    /// The sound of my shared screen is replaced with silence while I watch a
    /// video (F531 to F533): its viewers would hear it twice.
    SilentWhileWatching,
    /// Image demandée, pas encore reçue.
    RequestingImage,
    /// Partage regardé sans son.
    Silent,
    /// Curseur du volume du partage regardé (F123).
    VolumeSlider,
    /// Bouton qui sort du plein écran.
    ExitFullscreen,
    /// Bouton qui passe en plein écran.
    Fullscreen,
    /// Partager hors du vocal.
    JoinVoiceToShare,
    /// Regarder hors du vocal du partage.
    JoinVoiceToWatch,
    /// Droit de partager retiré pendant le partage (F119).
    NoLongerAllowed,
    /// Stopped by the server, for a reason this version does not know.
    StoppedByServer,
    /// The shared window closed (F555).
    WindowClosed,
    /// The capture stopped for another reason: screen unplugged, stopped by the
    /// system or from its menu, graphics card lost.
    CaptureEnded,
    /// Liaison vidéo perdue pendant le partage émis.
    SendingLinkLost,
    /// Liaison vidéo perdue pendant le partage regardé.
    WatchingLinkLost,
    /// Refus : trois partages dans le canal (F118).
    LimitReached,
    /// Refus : le droit de partager du canal (F119).
    Forbidden,
    /// Refus : hors du vocal, ou déjà en train de partager.
    JoinFirst,
    /// Refus de regarder : le partage est arrêté.
    Ended,
    /// Refus de regarder : hors du vocal du partage.
    JoinSharerVoice,
    /// Source préparée perdue avant d'être reliée.
    SourceLost,
    /// Session vidéo impossible à ouvrir.
    VideoLinkFailed,
    /// Aucun décodeur vidéo sur le système.
    NoDecoder,
    /// Décodeur interrompu au démarrage.
    DecoderInterrupted,
    /// Fenêtre de choix du système interrompue.
    PickerInterrupted,
    /// The source chosen in the list is gone (F452).
    PickedSourceGone,
    /// The window chosen in the list is minimised (F451).
    PickedWindowMinimized,
    /// Arrêt du partage émis, ou d'un autre par un admin (F124).
    Stop,
}

impl ShareLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::share::label(self),
            Lang::En => en::share::label(self),
        }
    }

    /// Texte dans chaque langue, pour un message gardé avant d'être
    /// affiché.
    pub fn translated(self) -> Translated {
        Translated::new(|lang| self.text(lang).to_owned())
    }
}

/// Libellé du partage regardé : liste des canaux, vue d'appel, fenêtre
/// à part et plein écran (F120, F122, F154, F185).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewerLabel {
    /// Regarder un partage (F120).
    Watch,
    /// Ne plus regarder, depuis la liste ou la vue d'appel.
    StopWatching,
    /// Ne plus regarder, depuis la fenêtre à part (F154).
    StopWatchingWindow,
    /// Hides my own share in the call (F459).
    HideOwn,
    /// Shows it again.
    ShowOwn,
    /// Watches every share of the channel (F461).
    WatchAll,
    /// Cuts the sound of a watched share (F463).
    MuteShare,
    /// Turns it on.
    UnmuteShare,
    /// Shows a video large, the others small (F462).
    Enlarge,
    /// All the same size again (F462).
    BackToGrid,
    /// Mark of a video the server sends in less than what is displayed, the
    /// connection being too slow (F487).
    SlowConnection,
    /// Partage sans son, dans la liste des canaux (F122).
    SilentInList,
    /// Ouvre le partage regardé dans une fenêtre à part (F154).
    OpenInWindow,
    /// Ramène le partage regardé de sa fenêtre à part.
    BringBack,
    /// Image montrée dans la fenêtre plein écran.
    ShownFullscreen,
    /// Image pas encore arrivée.
    WaitingForImage,
    /// Rappel de la fenêtre plein écran.
    EscapeFullscreen,
}

impl ViewerLabel {
    /// Texte dans la langue demandée.
    pub fn text(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Fr => fr::share::viewer(self),
            Lang::En => en::share::viewer(self),
        }
    }
}

/// Phrase du partage d'écran, avec ses paramètres.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShareText {
    /// Partage impossible sur ce système (F129).
    Unavailable(UnavailableReason),
    /// Image trop lourde pour le plafond du serveur, en Mbit/s s'il est
    /// connu (F125).
    TooLarge(Option<u32>),
    /// Titre de la fenêtre du partage regardé, selon la source.
    SharedBy(Option<ShareSource>, String),
    /// Titre de la fenêtre détachée du partage.
    WindowTitle(String),
    /// Écran dans la liste du choix de la source : rang, « principal »,
    /// définition.
    Screen(ScreenName),
    /// Rappel : le partage est ouvert dans une fenêtre.
    OpenInWindow(String),
    /// Barre d'appel hors de la vue d'appel : un partage est regardé
    /// (F185).
    Watching(String),
    /// The same with several watched shares: how many.
    WatchingSeveral(usize),
    /// Partage d'un autre, dans la liste des canaux.
    Sharing(String, ShareSource),
    /// Who watches a share, for the sharer and the admins (F460).
    Watchers(Vec<String>),
    /// Partage refusé, avec la raison.
    Refused(String),
    /// Another source or setting impossible: the previous one goes on (F456).
    ChangeRefused(String),
    /// Arrêt refusé, avec la raison.
    StopFailed(String),
    /// Regarder refusé, avec la raison.
    WatchFailed(String),
    /// Partage émis interrompu, avec la raison.
    Interrupted(String),
    /// Source impossible à ouvrir, avec la raison.
    PickFailed(String),
    /// Partage regardé impossible à afficher, avec la raison.
    ViewFailed(String),
}

impl ShareText {
    /// Texte dans la langue demandée.
    pub fn text(&self, lang: Lang) -> String {
        match lang {
            Lang::Fr => fr::share::text(self),
            Lang::En => en::share::text(self),
        }
    }
}
