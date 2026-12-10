//! Actions sur les réponses (F211, F216). Le clic sur le message cité est
//! un saut ordinaire (`Intent::JumpToMessage`, F214) ; Échap annule la
//! bande comme son bouton (`Intent::Cancel`).

use disvoice_protocol::MessageId;

/// Action de l'utilisateur sur les réponses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplyIntent {
    /// « Répondre » sur un message du canal affiché : la bande « Réponse
    /// à {pseudo} » s'affiche au-dessus de la saisie (F211).
    Start(MessageId),
    /// Bouton d'annulation de la bande (F211).
    Cancel,
    /// Case « Me prévenir quand on répond à mes messages » de l'onglet
    /// « Apparence » (F216).
    ToggleNotice,
}
