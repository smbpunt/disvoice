//! One-line excerpt of a message (F193), ready to draw: nothing in it
//! is clickable, a spoiler stays hidden. Drawn from `crates/text`.

use disvoice_text::{Excerpt, SegmentKind};

use super::rich::mask;

/// Piece of an excerpt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExcerptPart {
    /// Text, without line breaks.
    pub text: String,
    /// How to display it.
    pub look: ExcerptLook,
}

/// How to display a piece of an excerpt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExcerptLook {
    /// Texte ordinaire.
    Text,
    /// Spoiler, always hidden (F193): its text is already replaced by
    /// the thread's mask (one `x` per character, blanks kept).
    Spoiler,
    /// Word found by the search, highlighted (F222); never in
    /// a hidden spoiler.
    Highlight,
}

/// Pieces of an excerpt: the only path of the four excerpts (quoted line,
/// pinned, results, "Talking about you") to the view. The text of a
/// spoiler is hidden there by the thread's rule (`rich::mask`): the view
/// never receives the real text (F193).
pub(super) fn parts(excerpt: &Excerpt) -> Vec<ExcerptPart> {
    excerpt
        .segments()
        .iter()
        .map(|segment| match segment.kind {
            SegmentKind::Text => part(segment.text.clone(), ExcerptLook::Text),
            SegmentKind::Spoiler => part(mask(&segment.text), ExcerptLook::Spoiler),
            // Only the excerpt of a search result
            // (`search_excerpt`) has any, never in a spoiler.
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

    /// F193: the common path of the four excerpts lets neither the
    /// text nor the emoji of a spoiler through; the mask is the thread's.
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

    /// F222, F193: in a result, a word found in the spoiler is not
    /// highlighted; only the visible word is.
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
