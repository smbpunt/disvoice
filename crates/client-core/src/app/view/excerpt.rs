//! Extrait d'un message sur une ligne (F193), prêt à dessiner : rien n'y
//! est cliquable, un spoiler y reste masqué. Tiré par `crates/text`.

use disvoice_text::{Excerpt, SegmentKind};

use super::rich::mask;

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
    /// Spoiler, toujours masqué (F193) : son texte est déjà remplacé par
    /// le cache du fil (un `x` par caractère, blancs gardés).
    Spoiler,
    /// Mot trouvé par la recherche, mis en évidence (F222) ; jamais dans
    /// un spoiler masqué.
    Highlight,
}

/// Morceaux d'un extrait : seul chemin des quatre extraits (ligne citée,
/// épinglés, résultats, « On parle de vous ») vers la vue. Le texte d'un
/// spoiler y est caché par la règle du fil (`rich::mask`) : la vue ne
/// reçoit jamais le vrai texte (F193).
pub(super) fn parts(excerpt: &Excerpt) -> Vec<ExcerptPart> {
    excerpt
        .segments()
        .iter()
        .map(|segment| match segment.kind {
            SegmentKind::Text => part(segment.text.clone(), ExcerptLook::Text),
            SegmentKind::Spoiler => part(mask(&segment.text), ExcerptLook::Spoiler),
            // Seul l'extrait d'un résultat de recherche
            // (`search_excerpt`) en a, jamais dans un spoiler.
            SegmentKind::Highlight => part(segment.text.clone(), ExcerptLook::Highlight),
        })
        .collect()
}

fn part(text: String, look: ExcerptLook) -> ExcerptPart {
    ExcerptPart { text, look }
}

#[cfg(test)]
mod tests {
    use disvoice_text::{Query, excerpt, parse, search_excerpt};

    use super::{ExcerptLook, ExcerptPart, mask, parts};

    fn part(text: &str, look: ExcerptLook) -> ExcerptPart {
        ExcerptPart {
            text: text.to_owned(),
            look,
        }
    }

    /// F193 : le chemin commun des quatre extraits ne laisse passer ni le
    /// texte ni l'emoji d'un spoiler ; le cache est celui du fil.
    #[test]
    fn a_spoiler_reaches_the_view_masked() {
        let parts = parts(&excerpt(&parse("fin : ||il meurt 😱||")));
        assert_eq!(
            parts,
            [
                part("fin : ", ExcerptLook::Text),
                part("xx xxxxx x", ExcerptLook::Spoiler),
            ]
        );
        assert_eq!(parts[1].text, mask("il meurt 😱"));
    }

    /// F222, F193 : dans un résultat, un mot trouvé dans le spoiler n'est
    /// pas mis en évidence ; seul le mot visible l'est.
    #[test]
    fn a_found_word_in_a_spoiler_stays_masked() {
        let document = parse("Été ||été 🌞||");
        let parts = parts(&search_excerpt(&Query::new("été"), &document));
        assert_eq!(
            parts,
            [
                part("Été", ExcerptLook::Highlight),
                part(" ", ExcerptLook::Text),
                part("xxx x", ExcerptLook::Spoiler),
            ]
        );
    }
}
