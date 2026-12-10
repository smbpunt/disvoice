//! Actions des emojis et des réactions (F203 à F210).

use disvoice_protocol::{Emoji, MessageId};

use super::super::emoji::EmojiCategory;

/// Action sur le sélecteur d'emojis ou sur les réactions d'un message du
/// canal affiché.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactIntent {
    /// Bouton emoji de la zone d'écriture : ouvre le sélecteur, dont le
    /// choix va dans le brouillon (F203).
    OpenForDraft,
    /// « Réagir » sur un message : ouvre le sélecteur, dont le choix
    /// devient ma réaction (F206).
    OpenForMessage(MessageId),
    /// Échap ou clic à côté : ferme le sélecteur (F203).
    ClosePicker,
    /// Onglet d'une catégorie du sélecteur : la recherche est vidée.
    ShowCategory(EmojiCategory),
    /// Clic sur un emoji du sélecteur.
    Pick(Emoji),
    /// Entrée dans la recherche : le premier emoji trouvé.
    PickFirst,
    /// Clic sur une pastille : ajoute ma réaction ou la retire (F207).
    Toggle(MessageId, Emoji),
    /// « Retirer » d'une pastille, pour un admin : l'emoji disparaît du
    /// message pour tous (F210).
    Clear(MessageId, Emoji),
    /// Le curseur entre sur une pastille ou sur son infobulle, ou en sort :
    /// l'infobulle « qui a réagi » est ouverte tant qu'il est sur l'une des
    /// deux (F208), quel que soit l'ordre d'arrivée des deux annonces.
    Pointer(MessageId, Emoji, HoverSpot, PointerMove),
}

/// Ce que survole le curseur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverSpot {
    /// La pastille.
    Chip,
    /// Son infobulle.
    Tip,
}

/// Le curseur entre ou sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerMove {
    /// Il entre.
    Entered,
    /// Il sort.
    Left,
}
