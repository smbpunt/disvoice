//! One-line excerpt of a message (F193), ready to draw: nothing in it
//! is clickable, a spoiler stays hidden. Drawn from `crates/text`.

use disvoice_protocol::{ChatMessage, FileName};
use disvoice_text::{Excerpt, Query, SegmentKind};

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

/// Excerpt of a message without text: the name of its first file, as it
/// is (T83); a message with text keeps the excerpt of its text.
pub(super) fn or_file(
    parts: Vec<ExcerptPart>,
    body: &str,
    file: Option<&FileName>,
) -> Vec<ExcerptPart> {
    match file {
        Some(name) if body.trim().is_empty() => vec![part(name.to_string(), ExcerptLook::Text)],
        Some(_) | None => parts,
    }
}

/// Excerpt of a search result (F245): the first file whose name holds a
/// searched word is named, alone for a message without text, after the
/// excerpt of its text otherwise. Without such a file, the excerpt is
/// that of the other excerpts (`or_file`).
pub(super) fn result_parts(
    parts: Vec<ExcerptPart>,
    message: &ChatMessage,
    words: &Query,
) -> Vec<ExcerptPart> {
    let body = message.content.body_text();
    match found_file(message, words) {
        Some(name) if body.trim().is_empty() => vec![part(name.to_string(), ExcerptLook::Text)],
        Some(name) => {
            let mut parts = parts;
            parts.push(part(" · ".to_owned(), ExcerptLook::Text));
            parts.push(part(name.to_string(), ExcerptLook::Text));
            parts
        }
        None => or_file(parts, body, first_file(message)),
    }
}

/// First file of a message whose name a searched word finds, by the rule
/// of F221 (the start of a word, case and accents ignored).
fn found_file<'a>(message: &'a ChatMessage, words: &Query) -> Option<&'a FileName> {
    message
        .content
        .attachments()
        .iter()
        .map(|attachment| &attachment.name)
        .find(|name| {
            words
                .words()
                .iter()
                .any(|word| disvoice_text::matches(word, name.as_str()))
        })
}

/// First file of a message, named by the excerpts of a message without
/// text.
pub(super) fn first_file(message: &ChatMessage) -> Option<&FileName> {
    message
        .content
        .attachments()
        .first()
        .map(|attachment| &attachment.name)
}

#[cfg(test)]
mod tests {
    use disvoice_text::{Query, excerpt, parse, search_excerpt};

    use disvoice_protocol::FileName;

    use super::{ExcerptLook, ExcerptPart, mask, or_file, parts};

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

    /// T83: the excerpt of a message without text (quoted, pinned,
    /// result, "Talking about you") names its first file, as it is.
    #[test]
    fn a_message_without_text_names_its_first_file() {
        let name = FileName::new("plan_**v2**.pdf").unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            or_file(Vec::new(), "  ", Some(&name)),
            [part("plan_**v2**.pdf", ExcerptLook::Text)]
        );
        let text = parts(&excerpt(&parse("bonjour")));
        assert_eq!(or_file(text.clone(), "bonjour", Some(&name)), text);
        assert!(or_file(Vec::new(), "", None).is_empty());
    }
}
