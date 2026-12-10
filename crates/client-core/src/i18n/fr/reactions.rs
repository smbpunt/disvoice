//! Emojis et réactions, en français.

use crate::app::EmojiCategory;
use crate::i18n::reactions::ReactionText;

pub(crate) fn text(text: &ReactionText) -> String {
    match text {
        ReactionText::React => "Réagir".to_owned(),
        ReactionText::Remove => "Retirer".to_owned(),
        ReactionText::EmojiButton => "Emoji".to_owned(),
        ReactionText::Search => "Rechercher un emoji".to_owned(),
        ReactionText::NoResult => "Aucun emoji trouvé".to_owned(),
        ReactionText::Loading => "Chargement…".to_owned(),
        ReactionText::ReactorsFailed => "Liste indisponible".to_owned(),
        ReactionText::Reactors { names, others } => reactors(names, *others),
        ReactionText::Category(category) => category_name(*category).to_owned(),
        ReactionText::Failed(reason) => format!("Réaction refusée : {reason}"),
    }
}

/// « alice, bob et 1 autre » : texte de F208, « et {n} autres », au
/// singulier pour une seule personne.
fn reactors(names: &[String], others: u32) -> String {
    let list = names.join(", ");
    match others {
        0 => list,
        1 => format!("{list} et 1 autre"),
        many => format!("{list} et {many} autres"),
    }
}

fn category_name(category: EmojiCategory) -> &'static str {
    match category {
        EmojiCategory::Smileys => "Visages et émotions",
        EmojiCategory::People => "Personnes et corps",
        EmojiCategory::Animals => "Animaux et nature",
        EmojiCategory::Food => "Nourriture et boissons",
        EmojiCategory::Travel => "Voyages et lieux",
        EmojiCategory::Activities => "Activités",
        EmojiCategory::Objects => "Objets",
        EmojiCategory::Symbols => "Symboles",
        EmojiCategory::Flags => "Drapeaux",
    }
}
