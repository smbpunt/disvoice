//! Conversation context (F96): the last channel messages, within the
//! configured size limit. Only admin and bot messages enter it: the
//! [`Speaker`] type has no other case. A file attached to a message is
//! read by its name only (F261). Messages are kept whole, follow each
//! `nickname_changed` (author and mention spans, so the copy keeps the
//! latest nickname across a reconnection), and are read when the context
//! is built, through a [`Reading`]: an author or a mentioned member
//! renamed since shows with their current nickname (F280, F281). Every
//! nickname is quoted as data, like file names: it cannot pass for the
//! structure of the context.

use std::borrow::Cow;
use std::collections::VecDeque;

use disvoice_client_core::ServerState;
use disvoice_client_core::admin_tools::{quoted, visible};
use disvoice_protocol::{
    ChatMessage, FileKind, MentionSpan, MentionSpans, MessageContent, MessageId, Nickname,
    TextContent, UserId,
};

use crate::config::ContextLimits;
use crate::llm::{AssistantTurn, LlmMessage};

/// Author of a retained message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaker {
    /// An admin, named by their current nickname.
    Admin,
    /// The bot itself.
    Bot,
}

/// How a message is read: the current nickname of its author, and its
/// displayed text.
pub(crate) trait Reading {
    /// Current nickname of the author.
    fn author<'a>(&'a self, message: &'a ChatMessage) -> &'a str;

    /// Text of the body as it is displayed (F281), each mentioned
    /// nickname quoted as data.
    fn body<'a>(&'a self, content: &'a TextContent) -> Cow<'a, str>;
}

/// The server state follows the renames received during the session, and
/// gives the displayed text by the single function of the client
/// (`shown_text`).
impl Reading for ServerState {
    fn author<'a>(&'a self, message: &'a ChatMessage) -> &'a str {
        self.author_nickname(message).as_str()
    }

    fn body<'a>(&'a self, content: &'a TextContent) -> Cow<'a, str> {
        self.shown_text_marked(content.body_text(), content.mention_spans(), quoted)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    speaker: Speaker,
    message: ChatMessage,
}

/// Retained messages, oldest to newest.
#[derive(Debug)]
pub struct Conversation {
    limits: ContextLimits,
    entries: VecDeque<Entry>,
}

impl Conversation {
    /// Empty conversation.
    pub fn new(limits: ContextLimits) -> Self {
        Self {
            limits,
            entries: VecDeque::new(),
        }
    }

    /// Retains an admin or bot message; the oldest ones beyond the limit
    /// are forgotten.
    pub fn record(&mut self, speaker: Speaker, message: &ChatMessage) {
        self.entries.push_back(Entry {
            speaker,
            message: message.clone(),
        });
        while self.entries.len() > self.limits.messages() {
            self.entries.pop_front();
        }
    }

    /// A retained message was edited; an unknown message is ignored.
    pub fn edited(&mut self, message: &ChatMessage) {
        if let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.message.id == message.id)
        {
            entry.message = message.clone();
        }
    }

    /// `nickname_changed`: the retained messages take the new nickname,
    /// for their author and their mention spans.
    pub fn renamed(&mut self, user: UserId, nickname: &Nickname) {
        for entry in &mut self.entries {
            renamed_in(&mut entry.message, user, nickname);
        }
    }

    /// A message was deleted.
    pub fn deleted(&mut self, id: MessageId) {
        self.entries.retain(|entry| entry.message.id != id);
    }

    /// The channel was emptied (`history_reset`): nothing is retained.
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Context for the LLM, read through `reading`: the most recent
    /// messages that fit in the character limit, from the first to the
    /// last admin message (a provider refuses a conversation that ends
    /// with its own reply), with consecutive messages from the same side
    /// merged.
    pub(crate) fn context(&self, reading: &impl Reading) -> Vec<LlmMessage> {
        let mut budget = self.limits.chars();
        let mut kept = Vec::new();
        for entry in self.entries.iter().rev() {
            let text = render(entry, reading);
            let size = text.chars().count();
            if size > budget {
                break;
            }
            budget -= size;
            kept.push((entry.speaker, text));
        }
        kept.reverse();
        let is_admin = |(speaker, _): &(Speaker, String)| *speaker == Speaker::Admin;
        let kept = match (
            kept.iter().position(is_admin),
            kept.iter().rposition(is_admin),
        ) {
            (Some(first), Some(last)) => &kept[first..=last],
            (None, _) | (_, None) => &kept[..0],
        };
        merge(kept)
    }
}

/// Text of a message for the context: its displayed text, then one line
/// per file, « [image : capture.png] » or « [fichier : notes.pdf] »
/// (F261). The bot never downloads a file: the name is all it knows of it.
pub(crate) fn context_text(content: &TextContent, reading: &impl Reading) -> String {
    let mut lines: Vec<String> = Vec::new();
    if content.body().is_some() {
        lines.push(reading.body(content).into_owned());
    }
    for attachment in content.attachments() {
        let kind = match attachment.kind {
            FileKind::Image { .. } => "image",
            FileKind::File => "fichier",
        };
        lines.push(format!(
            "[{kind} : {}]",
            bracketed(attachment.name.as_str())
        ));
    }
    lines.join("\n")
}

/// A file name inside « [image : …] »: without invisible characters, and
/// a bracket in the name becomes a full-width one, so the name cannot
/// close the line and pass for the bot's own text.
fn bracketed(name: &str) -> String {
    visible(name)
        .chars()
        .map(|c| match c {
            '[' => '［',
            ']' => '］',
            other => other,
        })
        .collect()
}

/// A message after `nickname_changed`: its author and its spans of `user`
/// carry `nickname`.
fn renamed_in(message: &mut ChatMessage, user: UserId, nickname: &Nickname) {
    if message.author_id == user {
        message.author_nickname.clone_from(nickname);
    }
    let Some(content) = message.content.as_text() else {
        return;
    };
    let spans = content.mention_spans().as_slice();
    if !spans.iter().any(|span| span.user_id == user) {
        return;
    }
    let spans: Vec<MentionSpan> = spans
        .iter()
        .map(|span| MentionSpan {
            nickname: if span.user_id == user {
                nickname.clone()
            } else {
                span.nickname.clone()
            },
            ..span.clone()
        })
        .collect();
    // Same places in the same text: as valid as the spans they replace.
    let rebuilt = MentionSpans::new(spans).and_then(|spans| {
        TextContent::new(content.body().cloned(), content.attachments().to_vec())?
            .with_mention_spans(spans)
    });
    match rebuilt {
        Ok(content) => message.content = MessageContent::Text(content),
        Err(error) => tracing::warn!("mention spans not renamed: {error}"),
    }
}

/// Text of a message as the LLM sees it: current nickname first for an
/// admin, quoted as data so that it cannot imitate another line's author.
fn render(entry: &Entry, reading: &impl Reading) -> String {
    let text = match &entry.message.content {
        MessageContent::Text(content) => context_text(content, reading),
        // Never retained (`heard_event`): its title is not an admin's text.
        MessageContent::Playback(_) | MessageContent::Unknown => String::new(),
    };
    match entry.speaker {
        Speaker::Admin => format!("{} : {text}", quoted(reading.author(&entry.message))),
        Speaker::Bot => text,
    }
}

fn merge(kept: &[(Speaker, String)]) -> Vec<LlmMessage> {
    let mut messages: Vec<LlmMessage> = Vec::new();
    for (speaker, text) in kept {
        match (speaker, messages.last_mut()) {
            (Speaker::Admin, Some(LlmMessage::User(previous))) => {
                previous.push('\n');
                previous.push_str(text);
            }
            (Speaker::Bot, Some(LlmMessage::Assistant(previous))) => {
                previous.text.push('\n');
                previous.text.push_str(text);
            }
            (Speaker::Admin, _) => messages.push(LlmMessage::User(text.clone())),
            (Speaker::Bot, _) => messages.push(LlmMessage::Assistant(AssistantTurn {
                text: text.clone(),
                ..AssistantTurn::default()
            })),
        }
    }
    messages
}

#[cfg(test)]
pub(crate) mod tests;
