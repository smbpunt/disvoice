//! What `yt-dlp` said of the last videos: a piece launched right after its
//! description is downloaded without asking YouTube again.
//!
//! These answers hold signed links and the address of this machine: they are
//! kept in memory only, never shown, and given back to `yt-dlp` in the private
//! folder of its run.

use std::collections::VecDeque;
use std::time::Duration;

use disvoice_protocol::VideoId;
use serde_json::{Map, Value};
use tokio::time::Instant;

use super::answer;
use super::reason::Reason;
use super::run::Output;
use crate::extractor::Description;

/// Videos remembered: those launched, not yet played.
const MOST: usize = 8;

/// Largest answer remembered, in bytes. Most take less than 100 KB.
const LARGEST: usize = 512 << 10;

/// Age after which it is worth asking again: the links last six hours.
const FRESH: Duration = Duration::from_secs(3600);

/// Left out. Without its address, `yt-dlp` says that a link is refused
/// instead of starting again by itself, the second file glued to the first
/// one; the subtitles are most of the size.
const LEFT_OUT: [&str; 3] = ["webpage_url", "automatic_captions", "subtitles"];

/// Answer of `yt-dlp` about a video.
pub(super) struct Known {
    pub(super) description: Description,
    /// The same, as `yt-dlp` wants it back.
    pub(super) info: Vec<u8>,
}

impl Known {
    /// Reads the answer about the video `asked`.
    pub(super) fn read(output: &Output, asked: &VideoId) -> Result<Self, Reason> {
        let description = answer::describe(output, asked)?;
        let mut info: Map<String, Value> =
            serde_json::from_slice(&output.stdout).map_err(|_| Reason::Unknown)?;
        for name in LEFT_OUT {
            info.remove(name);
        }
        let info = serde_json::to_vec(&info).map_err(|_| Reason::Unknown)?;
        Ok(Self { description, info })
    }
}

/// The last answers, the oldest first.
#[derive(Default)]
pub(super) struct Memory(VecDeque<(VideoId, Instant, Known)>);

impl Memory {
    /// Remembers an answer, instead of the previous one about this video.
    pub(super) fn keep(&mut self, video: &VideoId, known: Known, now: Instant) {
        self.take(video, now);
        if known.info.len() <= LARGEST {
            self.0.push_back((video.clone(), now, known));
        }
        if self.0.len() > MOST {
            self.0.pop_front();
        }
    }

    /// The answer about this video, if it is still good. It serves once: a
    /// refused link stays refused.
    pub(super) fn take(&mut self, video: &VideoId, now: Instant) -> Option<Known> {
        self.0.retain(|(_, at, _)| now.duration_since(*at) < FRESH);
        let place = self.0.iter().position(|(known, _, _)| known == video)?;
        self.0.remove(place).map(|(_, _, known)| known)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn video(name: char) -> VideoId {
        VideoId::new(name.to_string().repeat(11)).unwrap()
    }

    fn known(name: char, more: &str) -> Known {
        let answer = json!({"id": video(name).as_str(), "title": "x", "duration": 60,
            "format_id": "251", "formats": [{"url": "https://signed"}], "filler": more,
            "webpage_url": "https://www.youtube.com/watch?v=x",
            "automatic_captions": {"fr": []}, "subtitles": {}});
        let output = Output {
            success: true,
            stdout: answer.to_string().into_bytes(),
            stderr: String::new(),
        };
        Known::read(&output, &video(name)).ok().unwrap()
    }

    #[test]
    fn the_answer_is_given_back_without_what_makes_yt_dlp_start_again() {
        let info: Value = serde_json::from_slice(&known('a', "").info).unwrap();
        assert_eq!(info["formats"][0]["url"], "https://signed");
        assert_eq!(info["duration"], 60);
        for left_out in LEFT_OUT {
            assert!(info.get(left_out).is_none(), "{left_out}");
        }
    }

    #[test]
    fn an_answer_serves_once_and_not_for_long() {
        let (mut memory, now) = (Memory::default(), Instant::now());
        memory.keep(&video('a'), known('a', ""), now);
        assert!(memory.take(&video('b'), now).is_none());
        assert!(memory.take(&video('a'), now).is_some());
        assert!(memory.take(&video('a'), now).is_none());
        memory.keep(&video('a'), known('a', ""), now);
        assert!(memory.take(&video('a'), now + FRESH).is_none());
    }

    #[test]
    fn few_and_small_answers_are_kept() {
        let (mut memory, now) = (Memory::default(), Instant::now());
        for name in 'a'..='z' {
            memory.keep(&video(name), known(name, ""), now);
            memory.keep(&video(name), known(name, ""), now);
        }
        assert_eq!(memory.0.len(), MOST);
        assert!(memory.take(&video('a'), now).is_none());
        assert!(memory.take(&video('s'), now).is_some());
        memory.keep(&video('b'), known('b', &"x".repeat(LARGEST)), now);
        assert!(memory.take(&video('b'), now).is_none());
    }
}
