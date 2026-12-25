//! What may enter the command line of `yt-dlp`: checked identifiers, bounded text.

use anyhow::{Result, ensure};

fn plain(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VideoId(String);

impl VideoId {
    pub fn parse(text: &str) -> Result<Self> {
        ensure!(text.len() == 11 && plain(text), "not a video identifier");
        Ok(Self(text.into()))
    }
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/watch?v={}", self.0)
    }
}

pub struct PlaylistId(String);

impl PlaylistId {
    pub fn parse(text: &str) -> Result<Self> {
        ensure!(
            (2..=64).contains(&text.len()) && plain(text),
            "not a playlist"
        );
        Ok(Self(text.into()))
    }
    pub fn url(&self) -> String {
        format!("https://www.youtube.com/playlist?list={}", self.0)
    }
}

/// One line, no control character, 200 characters at most.
pub struct SearchText(String);

impl SearchText {
    pub fn parse(text: &str) -> Result<Self> {
        let clean: String = text
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(200)
            .collect();
        ensure!(!clean.trim().is_empty(), "empty search");
        Ok(Self(clean.trim().into()))
    }
    pub fn query(&self, count: u8) -> String {
        format!("ytsearch{count}:{}", self.0)
    }
}
