//! What the program writes in its logs, seen from a test.

use std::cell::RefCell;
use std::io;
use std::sync::Once;

thread_local! {
    static WRITTEN: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

struct Writer;

impl io::Write for Writer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        WRITTEN.with_borrow_mut(|written| written.extend_from_slice(bytes));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The logs of this test, which has its thread and a runtime on it: the
/// others do not mix with it. Everything is kept, details included.
pub struct Logs;

impl Logs {
    /// From now on.
    pub fn start() -> Self {
        // One subscriber for all: with one per test, `tracing` can remember
        // from another thread that a message interests nobody.
        static ONCE: Once = Once::new();
        ONCE.call_once(|| {
            tracing_subscriber::fmt()
                .with_max_level(tracing::Level::TRACE)
                .with_ansi(false)
                .with_writer(|| Writer)
                .init();
            tracing::callsite::rebuild_interest_cache();
        });
        WRITTEN.take();
        Self
    }

    /// What was written since the last call.
    pub fn take(&self) -> String {
        String::from_utf8(WRITTEN.take()).unwrap()
    }
}
