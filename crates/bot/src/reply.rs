//! Reply displayed as it streams (F97): the text received from the LLM is
//! split into messages of at most 2,000 characters, and the display is
//! updated at most once per second. Pure logic: the module says what to
//! post or edit, the time is passed as a parameter.

use std::time::{Duration, Instant};

use disvoice_protocol::MAX_MESSAGE_CHARS;

/// Minimum gap between two display updates.
pub const UPDATE_INTERVAL: Duration = Duration::from_secs(1);

/// What to do in the channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplyAction {
    /// Post a new message (piece `index` of the reply).
    Post {
        /// Rank of the piece.
        index: usize,
        /// Text.
        text: String,
    },
    /// Edit the message already posted for piece `index`.
    Edit {
        /// Rank of the piece.
        index: usize,
        /// New text.
        text: String,
    },
}

/// Reply in progress.
#[derive(Debug, Default)]
pub struct Reply {
    text: String,
    shown: Vec<String>,
    last_update: Option<Instant>,
}

impl Reply {
    /// Appends text; control characters (except newline and tab) are
    /// removed, a chat message does not accept them.
    pub fn push(&mut self, delta: &str) {
        self.text.extend(
            delta
                .chars()
                .filter(|c| !c.is_control() || matches!(c, '\n' | '\t')),
        );
    }

    /// Appends a paragraph (bot notice, explained error).
    pub fn push_paragraph(&mut self, paragraph: &str) {
        if !self.text.trim().is_empty() {
            self.push("\n\n");
        }
        self.push(paragraph);
    }

    /// Has nothing been written?
    pub fn is_blank(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Wait before the next possible update; `None` if the display is
    /// up to date.
    pub fn wait(&self, now: Instant) -> Option<Duration> {
        if split(&self.text) == self.shown {
            return None;
        }
        Some(match self.last_update {
            Some(last) => UPDATE_INTERVAL.saturating_sub(now.saturating_duration_since(last)),
            None => Duration::ZERO,
        })
    }

    /// Updates to make now: none if the display is up to date or if the
    /// last one is less than a second old.
    pub fn due(&mut self, now: Instant) -> Vec<ReplyAction> {
        if self.wait(now) != Some(Duration::ZERO) {
            return Vec::new();
        }
        let pieces = split(&self.text);
        let mut actions = Vec::new();
        for (index, piece) in pieces.iter().enumerate() {
            match self.shown.get(index) {
                None => actions.push(ReplyAction::Post {
                    index,
                    text: piece.clone(),
                }),
                Some(shown) if shown != piece => actions.push(ReplyAction::Edit {
                    index,
                    text: piece.clone(),
                }),
                Some(_) => {}
            }
        }
        self.shown = pieces;
        self.last_update = Some(now);
        actions
    }
}

/// Splits a text into non-empty pieces of at most 2,000 characters,
/// preferably at a newline, otherwise at a space. Once a piece is full,
/// its cut no longer moves as the text grows.
pub fn split(text: &str) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        let end = rest
            .char_indices()
            .nth(MAX_MESSAGE_CHARS)
            .map_or(rest.len(), |(at, _)| at);
        let cut = if end == rest.len() {
            end
        } else {
            let window = &rest[..end];
            window
                .rfind('\n')
                .or_else(|| window.rfind(' '))
                .filter(|&at| at > end / 2)
                .unwrap_or(end)
        };
        let piece = rest[..cut].trim_end();
        if !piece.is_empty() {
            pieces.push(piece.to_owned());
        }
        rest = rest[cut..].trim_start();
    }
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    /// First text posted right away, then at most one update per
    /// second, up to the final text.
    #[test]
    fn updates_are_at_most_one_per_second() {
        let start = Instant::now();
        let mut reply = Reply::default();
        assert_eq!(reply.wait(start), None);
        reply.push("Bon");
        assert_eq!(
            reply.due(start),
            vec![ReplyAction::Post {
                index: 0,
                text: "Bon".into()
            }]
        );
        reply.push("jour");
        assert!(reply.due(at(start, 400)).is_empty());
        assert_eq!(reply.wait(at(start, 400)), Some(Duration::from_millis(600)));
        reply.push(" !");
        assert_eq!(
            reply.due(at(start, 1000)),
            vec![ReplyAction::Edit {
                index: 0,
                text: "Bonjour !".into()
            }]
        );
        assert_eq!(reply.wait(at(start, 1500)), None, "up to date");
    }

    /// Beyond 2,000 characters, the reply continues in a new message;
    /// the first one is frozen at a line end.
    #[test]
    fn long_reply_continues_in_a_new_message() {
        let start = Instant::now();
        let mut reply = Reply::default();
        let line = format!("{}\n", "a".repeat(99));
        reply.push(&line.repeat(19));
        assert_eq!(reply.due(start).len(), 1);
        reply.push(&line.repeat(5));
        let actions = reply.due(at(start, 1000));
        assert_eq!(actions.len(), 2, "{actions:?}");
        let ReplyAction::Edit { index: 0, text } = &actions[0] else {
            panic!("{actions:?}");
        };
        assert_eq!(text.chars().count(), 20 * 100 - 1);
        assert!(matches!(&actions[1], ReplyAction::Post { index: 1, .. }));
        reply.push("fin");
        let actions = reply.due(at(start, 2000));
        assert!(
            matches!(&actions[..], [ReplyAction::Edit { index: 1, .. }]),
            "{actions:?}"
        );
    }

    #[test]
    fn split_keeps_pieces_bounded_and_non_blank() {
        let text = "é".repeat(4_500);
        let pieces = split(&text);
        assert_eq!(pieces.len(), 3);
        assert!(
            pieces
                .iter()
                .all(|piece| piece.chars().count() <= MAX_MESSAGE_CHARS)
        );
        assert_eq!(pieces.concat(), text, "hard cut without a space");
        assert!(split("  \n \n").is_empty());
        let words = "mot ".repeat(600);
        let pieces = split(&words);
        assert!(pieces[0].ends_with("mot"), "cut at a space");
    }

    #[test]
    fn control_characters_are_dropped() {
        let mut reply = Reply::default();
        reply.push("a\u{0}b\r\nc\td");
        assert_eq!(split(&reply.text), vec!["ab\nc\td".to_owned()]);
        assert!(!reply.is_blank());
        reply.push_paragraph("note");
        assert!(reply.text.ends_with("d\n\nnote"));
    }
}
