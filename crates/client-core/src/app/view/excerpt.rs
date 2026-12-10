//! Extrait d'un message sur une ligne (F193), prêt à dessiner : rien n'y
//! est cliquable, un spoiler y reste masqué. Tiré par `crates/text`.

use disvoice_text::{Excerpt, SegmentKind};

/// Morceau d'un extrait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptPart {
    /// Texte, sans saut de ligne.
    pub text: String,
    /// Façon de l'afficher.
    pub look: ExcerptLook,
}

/// Façon d'afficher un morceau d'extrait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcerptLook {
    /// Texte ordinaire.
    Text,
    /// Spoiler, toujours masqué (F193).
    Spoiler,
    /// Mot trouvé par la recherche, mis en évidence (F222) ; jamais dans
    /// un spoiler masqué.
    Highlight,
}

/// Morceaux d'un extrait.
pub(super) fn parts(excerpt: &Excerpt) -> Vec<ExcerptPart> {
    excerpt
        .segments()
        .iter()
        .map(|segment| ExcerptPart {
            text: segment.text.clone(),
            look: match segment.kind {
                SegmentKind::Text => ExcerptLook::Text,
                SegmentKind::Spoiler => ExcerptLook::Spoiler,
                // Seul l'extrait d'un résultat de recherche
                // (`search_excerpt`) en a.
                SegmentKind::Highlight => ExcerptLook::Highlight,
            },
        })
        .collect()
}
