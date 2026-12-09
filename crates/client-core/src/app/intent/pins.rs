//! Actions sur les messages épinglés (F217, F218). Le clic sur un épinglé
//! de la liste est un saut ordinaire (`Intent::JumpToMessage`, F214).

use disvoice_protocol::MessageId;

/// Action de l'utilisateur sur les épinglés du canal affiché.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PinIntent {
    /// Bouton de l'en-tête du chat : ouvre la liste des épinglés dans la
    /// colonne de droite, ou la referme et rend la colonne aux membres
    /// (F218).
    Toggle,
    /// Épinglés plus anciens, au bas de la liste.
    More,
    /// « Épingler » sur un message (F217) ; le serveur juge du droit.
    Pin(MessageId),
    /// « Désépingler » sur un message épinglé (F217).
    Unpin(MessageId),
}
