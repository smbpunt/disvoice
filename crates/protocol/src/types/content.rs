//! Content of a message: its text, its files, or both, never neither
//! (F30, F234), and the mention spans of its text (F281); or the note of a
//! playback (F539).

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::types::files::{Attachment, FileName};
use crate::types::playback_note::PlaybackNote;
use crate::types::spans::MentionSpans;
use crate::types::text::MessageBody;
use crate::types::upload::{FileIds, UploadIds};

/// What a stored message holds: what a person wrote, or the note of a
/// playback. A note has no text: whoever reads a message has to say what
/// they do with it.
///
/// In JSON, the field `"kind"` of the message, `"text"` or `"playback"`,
/// and the fields of [`TextContent`] or of [`PlaybackNote`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MessageContent {
    /// Text and files.
    Text(TextContent),
    /// Music or video launched in a voice channel (F539).
    Playback(PlaybackNote),
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl MessageContent {
    /// Message with text only, without mention spans.
    pub fn text(body: MessageBody) -> Self {
        Self::Text(TextContent::text(body))
    }

    /// What a person wrote; `None` for a note or something unknown.
    pub fn as_text(&self) -> Option<&TextContent> {
        match self {
            Self::Text(content) => Some(content),
            Self::Playback(_) | Self::Unknown => None,
        }
    }

    /// Files, in the order of sending; only a text has some.
    pub fn attachments(&self) -> &[Attachment] {
        match self {
            Self::Text(content) => content.attachments(),
            Self::Playback(_) | Self::Unknown => &[],
        }
    }
}

impl From<TextContent> for MessageContent {
    fn from(content: TextContent) -> Self {
        Self::Text(content)
    }
}

/// Text and files of a stored message: at least one of the two, 0 to
/// `MAX_ATTACHMENTS` files without duplicates, in the order of sending,
/// and the mention spans of the text, which all fit in it (none without
/// text).
///
/// In JSON, three fields of the message: `"body"` (text or `null`),
/// `"attachments"` (list) and `"mention_spans"` (list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawTextContent", into = "RawTextContent")]
pub struct TextContent {
    body: Option<MessageBody>,
    attachments: Vec<Attachment>,
    mention_spans: MentionSpans,
}

#[derive(Serialize, Deserialize)]
struct RawTextContent {
    body: Option<MessageBody>,
    attachments: Vec<Attachment>,
    mention_spans: MentionSpans,
}

impl TextContent {
    /// Message with text only, without mention spans.
    pub fn text(body: MessageBody) -> Self {
        Self {
            body: Some(body),
            attachments: Vec::new(),
            mention_spans: MentionSpans::default(),
        }
    }

    /// Validates and builds the content, without mention spans.
    pub fn new(
        body: Option<MessageBody>,
        attachments: Vec<Attachment>,
    ) -> Result<Self, ValidationError> {
        // Same rules as a list of file identifiers: count and duplicates.
        FileIds::new(attachments.iter().map(|attachment| attachment.id).collect())?;
        check_not_empty(body.is_some(), attachments.is_empty())?;
        Ok(Self {
            body,
            attachments,
            mention_spans: MentionSpans::default(),
        })
    }

    /// Gives the text these mention spans, which must fit in it.
    pub fn with_mention_spans(mut self, spans: MentionSpans) -> Result<Self, ValidationError> {
        spans.check_fit(body_chars(self.body.as_ref()))?;
        self.mention_spans = spans;
        Ok(self)
    }

    /// Mention spans of the text, by increasing `start`.
    pub fn mention_spans(&self) -> &MentionSpans {
        &self.mention_spans
    }

    /// Text; `None` for a message made of files only.
    pub fn body(&self) -> Option<&MessageBody> {
        self.body.as_ref()
    }

    /// Text, empty for a message made of files only.
    pub fn body_text(&self) -> &str {
        self.body.as_ref().map_or("", MessageBody::as_str)
    }

    /// Files, in the order of sending.
    pub fn attachments(&self) -> &[Attachment] {
        &self.attachments
    }
}

impl TryFrom<RawTextContent> for TextContent {
    type Error = ValidationError;
    fn try_from(raw: RawTextContent) -> Result<Self, Self::Error> {
        Self::new(raw.body, raw.attachments)?.with_mention_spans(raw.mention_spans)
    }
}

impl From<TextContent> for RawTextContent {
    fn from(content: TextContent) -> Self {
        Self {
            body: content.body,
            attachments: content.attachments,
            mention_spans: content.mention_spans,
        }
    }
}

/// Text and uploads of `send_message`: at least one of the two.
///
/// In JSON, two fields of the request: `"body"` (text or `null`) and
/// `"attachments"` (list of upload identifiers; absent: none).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawOutgoingContent", into = "RawOutgoingContent")]
pub struct OutgoingContent {
    body: Option<MessageBody>,
    attachments: UploadIds,
}

#[derive(Serialize, Deserialize)]
struct RawOutgoingContent {
    body: Option<MessageBody>,
    #[serde(default)]
    attachments: UploadIds,
}

impl OutgoingContent {
    /// Message with text only.
    pub fn text(body: MessageBody) -> Self {
        Self {
            body: Some(body),
            attachments: UploadIds::default(),
        }
    }

    /// Validates and builds the content.
    pub fn new(body: Option<MessageBody>, attachments: UploadIds) -> Result<Self, ValidationError> {
        check_not_empty(body.is_some(), attachments.is_empty())?;
        Ok(Self { body, attachments })
    }

    /// Text; `None` for a message made of files only.
    pub fn body(&self) -> Option<&MessageBody> {
        self.body.as_ref()
    }

    /// Uploads that become the files of the message, in this order.
    pub fn attachments(&self) -> &UploadIds {
        &self.attachments
    }
}

impl TryFrom<RawOutgoingContent> for OutgoingContent {
    type Error = ValidationError;
    fn try_from(raw: RawOutgoingContent) -> Result<Self, Self::Error> {
        Self::new(raw.body, raw.attachments)
    }
}

impl From<OutgoingContent> for RawOutgoingContent {
    fn from(content: OutgoingContent) -> Self {
        Self {
            body: content.body,
            attachments: content.attachments,
        }
    }
}

/// What a reply shows of the quoted message: what a person wrote, or the
/// note of a playback. In JSON, the field `"kind"` of the reply, `"text"` or
/// `"playback"`, and the fields of [`QuotedText`] or of [`PlaybackNote`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum QuotedContent {
    /// Text, or name of the first file.
    Text(QuotedText),
    /// Note of a playback, whole.
    Playback(PlaybackNote),
    /// Said by a newer version: read, never written (F622).
    #[serde(other, skip_serializing)]
    Unknown,
}

impl QuotedContent {
    /// Quote of a message with text only, without mention spans.
    pub fn text(body: MessageBody) -> Self {
        Self::Text(QuotedText::text(body))
    }

    /// The quoted text; `None` for a note or something unknown.
    pub fn as_text(&self) -> Option<&QuotedText> {
        match self {
            Self::Text(content) => Some(content),
            Self::Playback(_) | Self::Unknown => None,
        }
    }

    /// Quote of a stored message.
    pub fn of(content: &MessageContent) -> Self {
        match content {
            MessageContent::Text(content) => Self::Text(QuotedText::of(content)),
            MessageContent::Playback(note) => Self::Playback(note.clone()),
            MessageContent::Unknown => Self::Unknown,
        }
    }
}

impl From<QuotedText> for QuotedContent {
    fn from(content: QuotedText) -> Self {
        Self::Text(content)
    }
}

/// What a reply shows of a quoted text (F193): the whole of it and the
/// name of its first file, at least one of the two, and the mention spans
/// of the text, which all fit in it (none without text).
///
/// In JSON, three fields of the reply: `"body"` (text or `null`),
/// `"attachment"` (file name or `null`) and `"mention_spans"` (list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawQuotedText", into = "RawQuotedText")]
pub struct QuotedText {
    body: Option<MessageBody>,
    attachment: Option<FileName>,
    mention_spans: MentionSpans,
}

#[derive(Serialize, Deserialize)]
struct RawQuotedText {
    body: Option<MessageBody>,
    attachment: Option<FileName>,
    mention_spans: MentionSpans,
}

impl QuotedText {
    /// Quote of a message with text only, without mention spans.
    pub fn text(body: MessageBody) -> Self {
        Self {
            body: Some(body),
            attachment: None,
            mention_spans: MentionSpans::default(),
        }
    }

    /// Quote of the text of a stored message, its mention spans included.
    fn of(content: &TextContent) -> Self {
        Self {
            body: content.body.clone(),
            attachment: content.attachments.first().map(|file| file.name.clone()),
            mention_spans: content.mention_spans.clone(),
        }
    }

    /// Validates and builds the quote, without mention spans.
    pub fn new(
        body: Option<MessageBody>,
        attachment: Option<FileName>,
    ) -> Result<Self, ValidationError> {
        check_not_empty(body.is_some(), attachment.is_none())?;
        Ok(Self {
            body,
            attachment,
            mention_spans: MentionSpans::default(),
        })
    }

    /// Gives the quoted text these mention spans, which must fit in it.
    pub fn with_mention_spans(mut self, spans: MentionSpans) -> Result<Self, ValidationError> {
        spans.check_fit(body_chars(self.body.as_ref()))?;
        self.mention_spans = spans;
        Ok(self)
    }

    /// Mention spans of the quoted text, by increasing `start`.
    pub fn mention_spans(&self) -> &MentionSpans {
        &self.mention_spans
    }

    /// Text of the quoted message; `None` if it has none.
    pub fn body(&self) -> Option<&MessageBody> {
        self.body.as_ref()
    }

    /// Text of the quoted message, empty if it has none.
    pub fn body_text(&self) -> &str {
        self.body.as_ref().map_or("", MessageBody::as_str)
    }

    /// Name of the first file of the quoted message, if any.
    pub fn attachment(&self) -> Option<&FileName> {
        self.attachment.as_ref()
    }
}

impl TryFrom<RawQuotedText> for QuotedText {
    type Error = ValidationError;
    fn try_from(raw: RawQuotedText) -> Result<Self, Self::Error> {
        Self::new(raw.body, raw.attachment)?.with_mention_spans(raw.mention_spans)
    }
}

impl From<QuotedText> for RawQuotedText {
    fn from(content: QuotedText) -> Self {
        Self {
            body: content.body,
            attachment: content.attachment,
            mention_spans: content.mention_spans,
        }
    }
}

/// A message, or its quote, needs text or a file.
fn check_not_empty(has_text: bool, no_files: bool) -> Result<(), ValidationError> {
    if !has_text && no_files {
        return Err(ValidationError::Inconsistent { field: "body" });
    }
    Ok(())
}

/// Number of characters of a text, 0 without text.
fn body_chars(body: Option<&MessageBody>) -> usize {
    body.map_or(0, |body| body.as_str().chars().count())
}
