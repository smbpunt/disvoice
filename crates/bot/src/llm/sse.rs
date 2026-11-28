//! Analyseur de flux SSE (Server-Sent Events), pur : il reçoit des octets
//! par morceaux, dans n'importe quel découpage, et rend les événements
//! complets. Fins de ligne `\n`, `\r\n` ou `\r` ; plusieurs lignes `data`
//! jointes par `\n` ; commentaires (`:`) et champs inconnus ignorés.

/// Longueur maximale d'une ligne : au-delà, le flux est refusé.
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

/// Événement complet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    /// Champ `event`, s'il y en a un.
    pub event: Option<String>,
    /// Lignes `data`, jointes par `\n`.
    pub data: String,
}

/// Flux refusé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("ligne SSE de plus de {MAX_LINE_BYTES} octets")]
pub struct LineTooLong;

/// Analyseur, à nourrir dans l'ordre d'arrivée.
#[derive(Debug, Default)]
pub struct SseParser {
    line: Vec<u8>,
    /// Dernière ligne terminée par `\r` : un `\n` qui suit la termine aussi.
    after_cr: bool,
    event: Option<String>,
    data: Option<String>,
}

impl SseParser {
    /// Analyseur vide.
    pub fn new() -> Self {
        Self::default()
    }

    /// Ajoute des octets et rend les événements terminés.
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

    /// Traite une ligne ; une ligne vide termine l'événement en cours.
    fn line_done(&mut self, line: &[u8]) -> Option<SseEvent> {
        if line.is_empty() {
            let event = self.event.take();
            return self.data.take().map(|data| SseEvent { event, data });
        }
        // Les octets de fin de ligne ne coupent jamais un caractère UTF-8.
        let line = String::from_utf8_lossy(line);
        let (field, value) = match line.split_once(':') {
            Some((field, value)) => (field, value.strip_prefix(' ').unwrap_or(value)),
            None => (line.as_ref(), ""),
        };
        match field {
            "" => {} // commentaire
            "event" => self.event = Some(value.to_owned()),
            "data" => match &mut self.data {
                Some(data) => {
                    data.push('\n');
                    data.push_str(value);
                }
                None => self.data = Some(value.to_owned()),
            },
            _ => {} // id, retry et champs inconnus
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

    /// Même résultat quel que soit le découpage, même au milieu d'un
    /// caractère UTF-8 ou entre `\r` et `\n`.
    #[test]
    fn any_split_gives_the_same_events() {
        let bytes = STREAM.as_bytes();
        for size in 1..bytes.len() {
            let mut parser = SseParser::new();
            let events: Vec<_> = bytes
                .chunks(size)
                .flat_map(|chunk| parser.feed(chunk).unwrap())
                .collect();
            assert_eq!(events, expected(), "morceaux de {size} octets");
        }
    }

    #[test]
    fn lone_cr_ends_lines_and_unfinished_event_waits() {
        let mut parser = SseParser::new();
        assert_eq!(parser.feed(b"data: a\r\rdata: b").unwrap().len(), 1);
        assert!(parser.feed(b"\n").unwrap().is_empty(), "pas de ligne vide");
        assert_eq!(parser.feed(b"\n").unwrap()[0].data, "b");
    }

    #[test]
    fn endless_line_is_refused() {
        let mut parser = SseParser::new();
        let big = vec![b'x'; MAX_LINE_BYTES + 1];
        assert_eq!(parser.feed(&big), Err(LineTooLong));
    }
}
