//! Content of a message as stored: the text, `''` for a message made of
//! files only (F30) or for the note of a playback (F539), its files and its
//! mention spans read as JSON lists built by SQLite, its note as an object.

use disvoice_protocol::{
    Attachment, FileName, MentionSpans, MessageBody, MessageContent, PlaybackNote, QuotedContent,
    QuotedText, TextContent, only_known,
};

use crate::storage::StoreError;
use crate::storage::sqlite::decode;

/// Text as written in the column `body`.
pub(in crate::storage::sqlite) fn body_to_sql(body: Option<&MessageBody>) -> &str {
    body.map_or("", MessageBody::as_str)
}

fn body_from_sql(body: String) -> Result<Option<MessageBody>, StoreError> {
    if body.is_empty() {
        return Ok(None);
    }
    decode(MessageBody::new(body)).map(Some)
}

/// Mention spans read as a JSON list, with the current nickname of each
/// identity (F281).
fn spans_from_sql(spans: &str) -> Result<MentionSpans, StoreError> {
    decode(serde_json::from_str(spans))
}

/// Content of a message: its text, its files and its mention spans,
/// `attachments` and `spans` being the JSON lists read with it.
pub(super) fn message(
    body: String,
    attachments: &str,
    spans: &str,
) -> Result<MessageContent, StoreError> {
    let files: Vec<Attachment> = decode(serde_json::from_str(attachments))?;
    let content = decode(TextContent::new(body_from_sql(body)?, files))?;
    let content = decode(content.with_mention_spans(spans_from_sql(spans)?))?;
    Ok(MessageContent::Text(content))
}

/// Quote of a message: its text, the name of its first file and its
/// mention spans.
pub(super) fn quoted(
    body: String,
    attachment: Option<String>,
    spans: &str,
) -> Result<QuotedContent, StoreError> {
    let attachment = attachment.map(FileName::new).transpose();
    let content = decode(QuotedText::new(body_from_sql(body)?, decode(attachment)?))?;
    let content = decode(content.with_mention_spans(spans_from_sql(spans)?))?;
    Ok(QuotedContent::Text(content))
}

/// Note of a playback read as a JSON object (F539).
pub(super) fn note(note: &str) -> Result<PlaybackNote, StoreError> {
    let note: PlaybackNote = decode(serde_json::from_str(note))?;
    decode(only_known(note))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F622: only what a server sends is read with tolerance, not the base.
    #[test]
    fn a_note_with_an_unknown_outcome_is_corrupt() {
        let json = |outcome: &str| {
            format!(
                r#"{{"media":"music","video_id":"dQw4w9WgXcQ","title":"a","outcome":"{outcome}"}}"#
            )
        };
        assert!(note(&json("launched")).is_ok());
        assert!(note(&json("from_the_future")).is_err());
    }

    #[test]
    fn files_are_read_from_their_json_list() {
        let json = r#"[{"id":3,"name":"a.png","size":10,"kind":{"type":"image","format":"png","width":4,"height":2}},{"id":4,"name":"b.pdf","size":1,"kind":{"type":"file"}}]"#;
        let content = message(String::new(), json, "[]").unwrap();
        assert_eq!(content.as_text().unwrap().body(), None);
        let names: Vec<&str> = content
            .attachments()
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, ["a.png", "b.pdf"]);
        let text = message("bonjour".into(), "[]", "[]").unwrap();
        assert_eq!(text.as_text().unwrap().body_text(), "bonjour");
    }

    #[test]
    fn spans_are_read_from_their_json_list() {
        let spans = r#"[{"start":6,"length":4,"user_id":2,"nickname":"Robert"}]"#;
        let content = message("salut @bob".into(), "[]", spans).unwrap();
        let read = content.as_text().unwrap().mention_spans().as_slice();
        assert_eq!((read[0].start.get(), read[0].length.get()), (6, 4));
        assert_eq!(read[0].nickname.as_str(), "Robert");
        let quote = quoted("salut @bob".into(), None, spans).unwrap();
        assert_eq!(
            quote.as_text().unwrap().mention_spans(),
            content.as_text().unwrap().mention_spans()
        );
        // A span beyond the text is a corrupt database.
        assert!(message("@bob".into(), "[]", spans).is_err());
    }

    #[test]
    fn an_empty_message_is_corrupt() {
        assert!(message(String::new(), "[]", "[]").is_err());
        assert!(quoted(String::new(), None, "[]").is_err());
        assert_eq!(
            quoted(String::new(), Some("a.pdf".into()), "[]")
                .unwrap()
                .as_text()
                .unwrap()
                .body(),
            None
        );
    }
}
