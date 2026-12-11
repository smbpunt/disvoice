//! Content of a message: its text, its files, or both, never neither
//! (F30, F234).

use serde::{Deserialize, Serialize};

use crate::error::ValidationError;
use crate::types::files::{Attachment, FileName};
use crate::types::text::MessageBody;
use crate::types::upload::{FileIds, UploadIds};

/// Text and files of a stored message: at least one of the two, 0 to
/// `MAX_ATTACHMENTS` files without duplicates, in the order of sending.
///
/// In JSON, two fields of the message: `"body"` (text or `null`) and
/// `"attachments"` (list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawMessageContent", into = "RawMessageContent")]
pub struct MessageContent {
    body: Option<MessageBody>,
    attachments: Vec<Attachment>,
}

#[derive(Serialize, Deserialize)]
struct RawMessageContent {
    body: Option<MessageBody>,
    attachments: Vec<Attachment>,
}

impl MessageContent {
    /// Message with text only.
    pub fn text(body: MessageBody) -> Self {
        Self {
            body: Some(body),
            attachments: Vec::new(),
        }
    }

    /// Validates and builds the content.
    pub fn new(
        body: Option<MessageBody>,
        attachments: Vec<Attachment>,
    ) -> Result<Self, ValidationError> {
        // Same rules as a list of file identifiers: count and duplicates.
        FileIds::new(attachments.iter().map(|attachment| attachment.id).collect())?;
        check_not_empty(body.is_some(), attachments.is_empty())?;
        Ok(Self { body, attachments })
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

impl TryFrom<RawMessageContent> for MessageContent {
    type Error = ValidationError;
    fn try_from(raw: RawMessageContent) -> Result<Self, Self::Error> {
        Self::new(raw.body, raw.attachments)
    }
}

impl From<MessageContent> for RawMessageContent {
    fn from(content: MessageContent) -> Self {
        Self {
            body: content.body,
            attachments: content.attachments,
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

/// What a reply shows of the quoted message (F193): its whole text and the
/// name of its first file, at least one of the two.
///
/// In JSON, two fields of the reply: `"body"` (text or `null`) and
/// `"attachment"` (file name or `null`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "RawQuotedContent", into = "RawQuotedContent")]
pub struct QuotedContent {
    body: Option<MessageBody>,
    attachment: Option<FileName>,
}

#[derive(Serialize, Deserialize)]
struct RawQuotedContent {
    body: Option<MessageBody>,
    attachment: Option<FileName>,
}

impl QuotedContent {
    /// Quote of a message with text only.
    pub fn text(body: MessageBody) -> Self {
        Self {
            body: Some(body),
            attachment: None,
        }
    }

    /// Quote of a stored message.
    pub fn of(content: &MessageContent) -> Self {
        Self {
            body: content.body.clone(),
            attachment: content.attachments.first().map(|file| file.name.clone()),
        }
    }

    /// Validates and builds the quote.
    pub fn new(
        body: Option<MessageBody>,
        attachment: Option<FileName>,
    ) -> Result<Self, ValidationError> {
        check_not_empty(body.is_some(), attachment.is_none())?;
        Ok(Self { body, attachment })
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

impl TryFrom<RawQuotedContent> for QuotedContent {
    type Error = ValidationError;
    fn try_from(raw: RawQuotedContent) -> Result<Self, Self::Error> {
        Self::new(raw.body, raw.attachment)
    }
}

impl From<QuotedContent> for RawQuotedContent {
    fn from(content: QuotedContent) -> Self {
        Self {
            body: content.body,
            attachment: content.attachment,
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
