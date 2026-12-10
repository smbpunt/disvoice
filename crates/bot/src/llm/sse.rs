//! Pure SSE (Server-Sent Events) stream parser: it receives bytes in
//! chunks, split any way, and returns complete events. Line endings `\n`,
//! `\r\n` or `\r`; several `data` lines joined by `\n`; comments (`:`) and
//! unknown fields ignored.

/// Maximum length of a line: beyond it, the stream is refused.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

/// Complete event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// `event` field, if any.
    pub event: Option<String>,
    /// `data` lines, joined by `\n`.
    pub data: String,
}

/// Refused stream.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ligne SSE de plus de {MAX_LINE_BYTES} octets")]
pub struct LineTooLong;

/// Parser, to be fed in arrival order.
#[derive(Debug, Default)]
pub struct SseParser {
    line: Vec<u8>,
    /// Last line ended by `\r`: a following `\n` ends it too.
    after_cr: bool,
    event: Option<String>,
    data: Option<String>,
}

impl SseParser {
    /// Empty parser.
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends bytes and returns the finished events.
    pub fn feed(&mut self, bytes: &[u8]) -> Result<Vec<SseEvent>, LineTooLong> {
        let mut events = Vec::new();
        for &byte in bytes {
            let after_cr = std::mem::replace(&mut self.after_cr, false);
            match byte {
                b'\n' if after_cr => {}
                b'\n' | b'\r' => {
                    self.after_cr = byte == b'\r';
                    let line = std::mem::take(&mut self.line);
                    events.extend(self.line_done(&line));
                }
                _ => {
                    if self.line.len() >= MAX_LINE_BYTES {
                        return Err(LineTooLong);
                    }
                    self.line.push(byte);
                }
            }
        }
        Ok(events)
    }

    /// Handles a line; an empty line ends the current event.
    fn line_done(&mut self, line: &[u8]) -> Option<SseEvent> {
        if line.is_empty() {
            let event = self.event.take();
            return self.data.take().map(|data| SseEvent { event, data });
        }
        // Line-ending bytes never split a UTF-8 character.
        let line = String::from_utf8_lossy(line);
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line.as_ref(), ""),
        };
        match field {
            "" => {} // comment
            "event" => self.event = Some(value.to_owned()),
            "data" => match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_owned()),
            },
            _ => {} // id, retry and unknown fields
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STREAM: &str = "event: message_start\ndata: {\"a\":1}\n\n: ping\n\nevent: x\r\ndata: l1\r\ndata:l2\r\n\r\ndata: é\n\n";

    fn expected() -> Vec<SseEvent> {
        vec![
            SseEvent {
                event: Some("message_start".into()),
                data: "{\"a\":1}".into(),
            },
            SseEvent {
                event: Some("x".into()),
                data: "l1\nl2".into(),
            },
            SseEvent {
                event: None,
                data: "é".into(),
            },
        ]
    }

    #[test]
    fn whole_stream_at_once() {
        let mut parser = SseParser::new();
        assert_eq!(parser.feed(STREAM.as_bytes()).unwrap(), expected());
    }

    /// Same result whatever the split, even in the middle of a UTF-8
    /// character or between `\r` and `\n`.
    #[test]
    fn any_split_gives_the_same_events() {
        let bytes = STREAM.as_bytes();
        for size in 1..bytes.len() {
            let mut parser = SseParser::new();
            let events: Vec<_> = bytes
                .chunks(size)
                .flat_map(|chunk| parser.feed(chunk).unwrap())
                .collect();
            assert_eq!(events, expected(), "chunks of {size} bytes");
        }
    }

    #[test]
    fn lone_cr_ends_lines_and_unfinished_event_waits() {
        let mut parser = SseParser::new();
        assert_eq!(parser.feed(b"data: a\r\rdata: b").unwrap().len(), 1);
        assert!(parser.feed(b"\n").unwrap().is_empty(), "no empty line");
        assert_eq!(parser.feed(b"\n").unwrap()[0].data, "b");
    }

    #[test]
    fn endless_line_is_refused() {
        let mut parser = SseParser::new();
        let big = vec![b'x'; MAX_LINE_BYTES + 1];
        assert_eq!(parser.feed(&big), Err(LineTooLong));
    }
}
