//! One-line excerpt of a message (F193), ready to draw: nothing in it
//! is clickable, a spoiler stays hidden. Drawn from `crates/text`.

use disvoice_protocol::{ChatMessage, FileName, MessageContent, PlaybackNote};
use disvoice_text::{Excerpt, Query, SegmentKind};

use super::super::model::bodies::marked::restore;
use super::rich::mask;
use crate::app::playback::note_title;
use crate::i18n::{Lang, PlaybackText, VersionText};
use crate::state::ServerState;
use crate::state::shown::{Shown, written};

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
    /// Plain text.
    Text,
    /// Spoiler, always hidden (F193): its text is already replaced by
    /// the thread's mask (one `x` per character, blanks kept).
    Spoiler,
    /// Word found by the search, highlighted (F222); never in
    /// a hidden spoiler.
    Highlight,
}

/// Pieces of an excerpt: the only path of the four excerpts (quoted line,
/// pinned, results, "Talking about you") to the view. Each span marker
/// becomes its `@nickname` from the displayed text `shown`, as plain
/// text, as in the thread (F281). The text of a spoiler is hidden there by
/// the thread's rule (`rich::mask`): the view never receives the real text
/// (F193).
pub(super) fn parts(excerpt: &Excerpt, shown: &Shown<'_>) -> Vec<ExcerptPart> {
    excerpt
        .segments()
        .iter()
        .map(|segment| {
            let text = restore(&segment.text, shown);
            match segment.kind {
                SegmentKind::Text => part(text.into_owned(), ExcerptLook::Text),
                SegmentKind::Spoiler => part(mask(&text), ExcerptLook::Spoiler),
                // Only the excerpt of a search result
                // (`search_excerpt`) has any, never in a spoiler.
                SegmentKind::Highlight => part(text.into_owned(), ExcerptLook::Highlight),
            }
        })
        .collect()
}

/// Displayed text of a message, for the `@nickname` of its excerpt.
pub(super) fn shown_of<'a>(state: &'a ServerState, message: &'a ChatMessage) -> Shown<'a> {
    let (body, spans) = written(&message.content);
    state.shown(body, spans)
}

/// Excerpt of a message from its parsed `excerpt`: its text, or else the name
/// of its first file; the title of the note of a playback, as it is (F540).
pub(super) fn message_parts(
    excerpt: Option<&Excerpt>,
    state: &ServerState,
    message: &ChatMessage,
    lang: Lang,
) -> Vec<ExcerptPart> {
    match &message.content {
        MessageContent::Text(content) => {
            let shown = shown_of(state, message);
            let parts = excerpt.map(|excerpt| parts(excerpt, &shown));
            let parts = parts.unwrap_or_default();
            or_file(parts, content.body_text(), first_file(message))
        }
        MessageContent::Playback(note) => note_parts(note, lang),
        MessageContent::Unknown => unknown_parts(lang),
    }
}

/// In place of the excerpt of a message of a kind this version does not know
/// (F622).
pub(super) fn unknown_parts(lang: Lang) -> Vec<ExcerptPart> {
    let text = VersionText::UnknownMessage.text(lang).to_owned();
    vec![part(text, ExcerptLook::Text)]
}

/// Excerpt of the note of a playback: music or video, and its title drawn
/// character for character.
pub(super) fn note_parts(note: &PlaybackNote, lang: Lang) -> Vec<ExcerptPart> {
    let title = part(note_title(note), ExcerptLook::Text);
    vec![note_prefix(note, lang), title]
}

/// « Vidéo : », before a title.
fn note_prefix(note: &PlaybackNote, lang: Lang) -> ExcerptPart {
    let prefix = PlaybackText::NotePrefix(note.media()).text(lang);
    part(prefix, ExcerptLook::Text)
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
/// searched word is named (`with_found`). Without such a file, the
/// excerpt is that of the other excerpts (`or_file`). The parts of the note
/// of a playback are those of its title (F540).
pub(super) fn result_parts(
    parts: Vec<ExcerptPart>,
    message: &ChatMessage,
    words: &Query,
    lang: Lang,
) -> Vec<ExcerptPart> {
    match &message.content {
        MessageContent::Playback(note) => std::iter::once(note_prefix(note, lang))
            .chain(parts)
            .collect(),
        MessageContent::Unknown => unknown_parts(lang),
        MessageContent::Text(content) => match found_file(message, words) {
            Some(name) => with_found(parts, name),
            None => or_file(parts, content.body_text(), first_file(message)),
        },
    }
}

/// The name of a found file after the excerpt, separated by " · "; alone
/// when the excerpt shows nothing (no text, or no excerpt drawn), so a
/// result never starts with the separator.
fn with_found(parts: Vec<ExcerptPart>, name: &FileName) -> Vec<ExcerptPart> {
    let named = part(name.to_string(), ExcerptLook::Text);
    if parts.iter().all(|piece| piece.text.trim().is_empty()) {
        return vec![named];
    }
    let mut parts = parts;
    parts.push(part(" · ".to_owned(), ExcerptLook::Text));
    parts.push(named);
    parts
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

    use disvoice_protocol::{FileName, MentionSpans};

    use super::{Excerpt, ExcerptLook, ExcerptPart, mask, or_file, with_found};
    use crate::state::shown::shown;

    /// Pieces of an excerpt without span.
    fn parts(excerpt: &Excerpt) -> Vec<ExcerptPart> {
        let none = MentionSpans::default();
        super::parts(excerpt, &shown("", &none, |_| None))
    }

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

    /// F245: a found file follows the excerpt; without an excerpt (no
    /// text, or text with no excerpt drawn), its name stands alone and
    /// never after the separator.
    #[test]
    fn a_found_file_never_starts_with_the_separator() {
        let name = FileName::new("capture.png").unwrap_or_else(|error| panic!("{error}"));
        let text = parts(&excerpt(&parse("voici")));
        assert_eq!(
            with_found(text, &name),
            [
                part("voici", ExcerptLook::Text),
                part(" · ", ExcerptLook::Text),
                part("capture.png", ExcerptLook::Text),
            ]
        );
        let alone = [part("capture.png", ExcerptLook::Text)];
        assert_eq!(with_found(Vec::new(), &name), alone);
        assert_eq!(
            with_found(vec![part("  ", ExcerptLook::Text)], &name),
            alone
        );
    }
}
