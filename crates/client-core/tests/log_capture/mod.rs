//! Test process log: every `tracing` event and span,
//! at all levels and fields included, copied into a text
//! that a test reads back (nothing must leak into it, F132).

use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Log text, shared with the subscriber installed for the whole process.
type Journal = Arc<Mutex<String>>;

struct Capture {
    journal: Journal,
    next_span: AtomicU64,
}

impl Capture {
    fn append(&self, line: Line) {
        if let Ok(mut journal) = self.journal.lock() {
            journal.push_str(&line.0);
            journal.push('\n');
        }
    }
}

/// Une ligne : cible puis `champ=valeur`.
struct Line(String);

impl Line {
    fn new(metadata: &Metadata<'_>) -> Self {
        Self(format!("{} {}", metadata.level(), metadata.target()))
    }
}

impl Visit for Line {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        let _ = write!(self.0, " {}={value:?}", field.name());
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        let _ = write!(self.0, " {}={value}", field.name());
    }
}

impl Subscriber for Capture {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &Attributes<'_>) -> Id {
        let mut line = Line::new(span.metadata());
        span.record(&mut line);
        self.append(line);
        Id::from_u64(self.next_span.fetch_add(1, Ordering::Relaxed) + 1)
    }

    fn record(&self, _: &Id, values: &Record<'_>) {
        let mut line = Line(String::from("span"));
        values.record(&mut line);
        self.append(line);
    }

    fn record_follows_from(&self, _: &Id, _: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut line = Line::new(event.metadata());
        event.record(&mut line);
        self.append(line);
    }

    fn enter(&self, _: &Id) {}

    fn exit(&self, _: &Id) {}
}

/// Installs the subscriber for the whole process (once) and returns the log.
pub fn install() -> Journal {
    static JOURNAL: OnceLock<Journal> = OnceLock::new();
    Arc::clone(JOURNAL.get_or_init(|| {
        let journal = Journal::default();
        let capture = Capture {
            journal: Arc::clone(&journal),
            next_span: AtomicU64::new(0),
        };
        tracing::subscriber::set_global_default(capture).expect("single subscriber of the process");
        journal
    }))
}

/// Log text so far.
pub fn text(journal: &Journal) -> String {
    journal.lock().expect("journal lisible").clone()
}
