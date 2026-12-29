//! Tools of the tests: the fake `yt-dlp`, the fake extractor and the fake
//! server.

// Each test file uses a part of it.
#![allow(dead_code)]

use std::time::Duration;

pub mod clock;
pub mod extractor;
pub mod logs;
pub mod pieces;
pub mod program;
pub mod releases;
pub mod server;
pub mod updating;
pub mod webm;
pub mod yt_dlp;

/// Longest wait for something that must happen, on a loaded machine.
pub const PATIENCE: Duration = Duration::from_secs(30);

/// Waits until `done`.
pub async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let started = std::time::Instant::now();
    while !done() {
        assert!(started.elapsed() < PATIENCE, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// `future`, which must end.
pub async fn soon<T>(what: &str, future: impl Future<Output = T>) -> T {
    match tokio::time::timeout(PATIENCE, future).await {
        Ok(value) => value,
        Err(_) => panic!("never happened: {what}"),
    }
}
