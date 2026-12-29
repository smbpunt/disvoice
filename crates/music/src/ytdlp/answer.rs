//! Reading of what `yt-dlp` answers. It repeats what strangers wrote on
//! YouTube: texts are cleaned, numbers checked, and an entry that makes no
//! sense is left out.

use disvoice_protocol::companion::{FoundVideo, FoundVideos, ListedVideo, SourceText};
use disvoice_protocol::{
    MAX_PLAYBACK_MS, MAX_SOURCE_TEXT_CHARS, PLAYBACK_SEARCH_RESULTS, PlaybackCount,
    PlaybackDuration, VideoId, is_refused_in_preview,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

use super::reason::{self, Reason};
use super::run::Output;
use crate::extractor::{Description, Listing};

/// Shown when YouTube gives no channel name.
const UNKNOWN_CHANNEL: &str = "YouTube";

/// Video, alone or in a list. A field of an unexpected type counts as
/// absent.
#[derive(Deserialize)]
struct Video {
    #[serde(default, deserialize_with = "loose")]
    id: Option<String>,
    #[serde(default, deserialize_with = "loose")]
    title: Option<String>,
    #[serde(default, deserialize_with = "loose")]
    channel: Option<String>,
    /// In seconds.
    #[serde(default, deserialize_with = "loose")]
    duration: Option<f64>,
    #[serde(default, deserialize_with = "loose")]
    live_status: Option<String>,
    /// Chosen sound.
    #[serde(default, deserialize_with = "loose")]
    format_id: Option<String>,
}

/// Results of a search, or a playlist.
#[derive(Deserialize)]
struct List {
    /// Name of a playlist.
    #[serde(default, deserialize_with = "loose")]
    title: Option<String>,
    entries: Vec<Option<Video>>,
    #[serde(default, deserialize_with = "loose")]
    playlist_count: Option<u64>,
}

fn loose<'de, D: Deserializer<'de>, T: DeserializeOwned>(from: D) -> Result<Option<T>, D::Error> {
    let value = Value::deserialize(from)?;
    Ok(serde_json::from_value(value).ok())
}

/// Duration given by YouTube.
enum Length {
    /// Within the bounds of the protocol.
    Known(PlaybackDuration),
    /// Beyond 12 hours.
    TooLong,
    /// None, or one that makes no sense.
    Unknown,
}

impl Video {
    fn id(&self) -> Option<VideoId> {
        VideoId::new(self.id.as_deref()?).ok()
    }

    /// A live stream, one that has just ended or one that is announced.
    fn is_live(&self) -> bool {
        matches!(
            self.live_status.as_deref(),
            Some("is_live" | "is_upcoming" | "post_live")
        )
    }

    fn length(&self) -> Length {
        match self.duration.map(|seconds| (seconds * 1000.0).round()) {
            Some(ms) if ms > MAX_PLAYBACK_MS as f64 => Length::TooLong,
            // Between 1 and 12 hours in milliseconds: exact.
            Some(ms) if ms >= 1.0 => {
                PlaybackDuration::new(ms as u64).map_or(Length::Unknown, Length::Known)
            }
            Some(_) | None => Length::Unknown,
        }
    }

    /// Title, or the identifier for a title made of nothing.
    fn title(&self, id: &VideoId) -> Option<SourceText> {
        clean(self.title.as_deref()).or_else(|| SourceText::new(id.as_str()).ok())
    }
}

/// One line without invisible characters, cut to the size of the protocol;
/// `None` if nothing is left.
fn clean(text: Option<&str>) -> Option<SourceText> {
    let visible: String = text?
        .chars()
        .map(|c| {
            if c.is_whitespace() || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .filter(|c| !is_refused_in_preview(*c))
        .collect();
    let words: Vec<&str> = visible.split_whitespace().collect();
    let cut: String = words
        .join(" ")
        .chars()
        .take(MAX_SOURCE_TEXT_CHARS)
        .collect();
    SourceText::new(cut).ok()
}

/// The answer, or what the errors say; `yt-dlp` writes `null` when it found
/// nothing.
fn read<T: DeserializeOwned>(output: &Output) -> Result<T, Reason> {
    match serde_json::from_slice(&output.stdout) {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) | Err(_) => Err(reason::of_error(&output.stderr)),
    }
}

/// A list, empty only if it really is. One that YouTube cut short by refusing
/// this address is not given: what is missing would be lost.
fn read_list(output: &Output) -> Result<List, Reason> {
    let list: List = read(output)?;
    let empty = list.entries.is_empty();
    if (empty || !output.success)
        && let Some(refused) = reason::refusal(&output.stderr)
    {
        return Err(refused);
    }
    if empty && !output.success {
        return Err(reason::of_error(&output.stderr));
    }
    Ok(list)
}

/// Title and duration of the video `asked`.
pub(super) fn describe(output: &Output, asked: &VideoId) -> Result<Description, Reason> {
    let video: Video = read(output)?;
    let id = video.id().filter(|id| id == asked).ok_or(Reason::Unknown)?;
    if video.is_live() {
        return Err(Reason::Live);
    }
    let duration_ms = match video.length() {
        Length::Known(duration) => duration,
        Length::TooLong => return Err(Reason::TooLong),
        Length::Unknown => return Err(reason::of_missing_sound(&output.stderr)),
    };
    if video.format_id.is_none() {
        return Err(reason::of_missing_sound(&output.stderr));
    }
    let title = video.title(&id).ok_or(Reason::Unknown)?;
    Ok(Description { title, duration_ms })
}

/// First results of a search that can be launched.
pub(super) fn search(output: &Output) -> Result<FoundVideos, Reason> {
    let list = read_list(output)?;
    let results = list
        .entries
        .iter()
        .flatten()
        .filter_map(found)
        .take(PLAYBACK_SEARCH_RESULTS)
        .collect();
    FoundVideos::new(results).map_err(|_| Reason::Unknown)
}

fn found(video: &Video) -> Option<FoundVideo> {
    let Length::Known(duration_ms) = video.length() else {
        return None;
    };
    if video.is_live() {
        return None;
    }
    let video_id = video.id()?;
    Some(FoundVideo {
        title: video.title(&video_id)?,
        channel: clean(video.channel.as_deref()).or_else(|| clean(Some(UNKNOWN_CHANNEL)))?,
        video_id,
        duration_ms,
    })
}

/// First entries of a playlist, `limit` at most.
pub(super) fn list(output: &Output, limit: PlaybackCount) -> Result<Listing, Reason> {
    let list = read_list(output)?;
    let read = list.entries.len() as u64;
    let total = list.playlist_count.unwrap_or(read).max(read);
    let videos = list
        .entries
        .iter()
        .flatten()
        .filter_map(listed)
        .take(limit.get() as usize)
        .collect();
    Ok(Listing {
        title: clean(list.title.as_deref()),
        videos,
        total: u32::try_from(total).unwrap_or(u32::MAX),
    })
}

fn listed(video: &Video) -> Option<ListedVideo> {
    if video.is_live() {
        return None;
    }
    let duration_ms = match video.length() {
        Length::Known(duration) => Some(duration),
        Length::TooLong => return None,
        Length::Unknown => None,
    };
    let video_id = video.id()?;
    Some(ListedVideo {
        title: video.title(&video_id)?,
        video_id,
        duration_ms,
    })
}

#[cfg(test)]
mod tests;
