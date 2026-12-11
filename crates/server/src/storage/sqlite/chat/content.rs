//! Content of a message as stored: the text, `''` for a message made of
//! files only (F30), its files read as a JSON list built by SQLite, and its
//! mentions.

use disvoice_protocol::{
    Attachment, FileName, MentionSet, MentionedUsers, MessageBody, MessageContent, QuotedContent,
    UserId,
};

use crate::storage::StoreError;
use crate::storage::sqlite::{decode, id_from_sql};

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

/// Content of a message: its text and its files, `attachments` being the
/// JSON list read with it.
pub(super) fn message(body: String, attachments: &str) -> Result<MessageContent, StoreError> {
    let files: Vec<Attachment> = decode(serde_json::from_str(attachments))?;
    decode(MessageContent::new(body_from_sql(body)?, files))
}

/// Quote of a message: its text and the name of its first file.
pub(super) fn quoted(
    body: String,
    attachment: Option<String>,
) -> Result<QuotedContent, StoreError> {
    let attachment = attachment.map(FileName::new).transpose();
    decode(QuotedContent::new(
        body_from_sql(body)?,
        decode(attachment)?,
    ))
}

/// Mentions as in the database: `@tous`, or the identifiers separated by
/// commas.
pub(super) fn mentions(
    everyone: bool,
    mentioned: Option<String>,
) -> Result<MentionSet, StoreError> {
    if everyone {
        return Ok(MentionSet::Everyone);
    }
    let users = mentioned
        .iter()
        .flat_map(|list| list.split(','))
        .map(|id| id_from_sql(decode(id.parse::<i64>())?))
        .collect::<Result<Vec<UserId>, StoreError>>()?;
    Ok(MentionSet::Users {
        users: decode(MentionedUsers::new(users))?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_read_from_their_json_list() {
        let json = r#"[{"id":3,"name":"a.png","size":10,"kind":{"type":"image","format":"png","width":4,"height":2}},{"id":4,"name":"b.pdf","size":1,"kind":{"type":"file"}}]"#;
        let content = message(String::new(), json).unwrap();
        assert_eq!(content.body(), None);
        let names: Vec<&str> = content
            .attachments()
            .iter()
            .map(|file| file.name.as_str())
            .collect();
        assert_eq!(names, ["a.png", "b.pdf"]);
        let text = message("bonjour".into(), "[]").unwrap();
        assert_eq!(text.body_text(), "bonjour");
    }

    #[test]
    fn an_empty_message_is_corrupt() {
        assert!(message(String::new(), "[]").is_err());
        assert!(quoted(String::new(), None).is_err());
        assert_eq!(
            quoted(String::new(), Some("a.pdf".into())).unwrap().body(),
            None
        );
    }
}
