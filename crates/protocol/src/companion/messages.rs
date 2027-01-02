//! Text messages of the connection of the music program, in both
//! directions.

use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::companion::auth::CompanionAuth;
use crate::companion::values::{
    BlockLength, CompanionFailure, CompanionHealth, CompanionRefusal, FoundVideos, ListedVideos,
    MusicFrameIndex, SourceText, StreamId,
};
use crate::known::only_known;
use crate::types::binary::Challenge;
use crate::types::playback::PlaybackDuration;
use crate::types::playback_control::PlaybackSearch;
use crate::types::playback_queue::PlaybackCount;
use crate::types::values::RequestId;
use crate::types::youtube::{PlaylistId, VideoId};

/// Message of the server to the music program, tagged by the `type` field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToCompanion {
    // --- Connection ---
    /// First message: the challenge to sign.
    Hello {
        /// Protocol version of the server.
        protocol_version: u32,
        /// Random challenge, specific to this connection.
        challenge: Challenge,
    },
    /// The key is right: the program sends its `status`, then waits for
    /// requests.
    Accepted,
    /// The program is refused, or its key has just been withdrawn; the
    /// connection closes.
    Refused {
        /// Why.
        reason: CompanionRefusal,
    },
    /// Another program with the same key took its place; the connection
    /// closes, and this one stays idle until it is restarted.
    Replaced,

    // --- Requests, answered by their `request_id` ---
    /// Asks for the title and the duration of a video; answer `described`
    /// or `failed`.
    Describe {
        /// Number chosen by the server.
        request_id: RequestId,
        /// Video.
        video_id: VideoId,
    },
    /// Searches a title (F517); answer `found` or `failed`.
    Search {
        /// Number chosen by the server.
        request_id: RequestId,
        /// Searched title.
        text: PlaybackSearch,
    },
    /// Asks for the first entries of a playlist; answer one or several
    /// `listed`, or `failed`.
    List {
        /// Number chosen by the server.
        request_id: RequestId,
        /// Playlist.
        playlist_id: PlaylistId,
        /// Maximum number of entries.
        limit: PlaybackCount,
    },

    // --- Pieces of music, named by their `stream` ---
    /// Prepares a piece of music; answer `opened` or `stream_failed`.
    Open {
        /// Number chosen by the server.
        stream: StreamId,
        /// Video whose sound is wanted.
        video_id: VideoId,
    },
    /// Asks for frames, sent as one or several blocks
    /// ([`MusicBlock`](crate::companion::MusicBlock)) in order; `end` if the
    /// piece finishes before.
    Read {
        /// Piece of music.
        stream: StreamId,
        /// First frame.
        from: MusicFrameIndex,
        /// Number of frames.
        count: BlockLength,
    },
    /// The piece of music is over for the server: nothing more is sent.
    Close {
        /// Piece of music.
        stream: StreamId,
    },
}

/// Text message of the music program to the server, tagged by the `type`
/// field. The server believes none of it: an answer it did not ask for is
/// ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", remote = "Self")]
pub enum FromCompanion {
    /// Answer to `hello`.
    Auth(CompanionAuth),
    /// State of the program, after `accepted` and at each change (F546).
    Status(CompanionHealth),
    /// Answer to `describe`.
    Described {
        /// Answered request.
        request_id: RequestId,
        /// Title of the video.
        title: SourceText,
        /// Its duration.
        duration_ms: PlaybackDuration,
    },
    /// Answer to `search`.
    Found {
        /// Answered request.
        request_id: RequestId,
        /// Results.
        results: FoundVideos,
    },
    /// Answer to `list`, or a part of it: the parts come in order, each with
    /// the same `title` and `total`, and make one request only.
    Listed {
        /// Answered request.
        request_id: RequestId,
        /// Name of the playlist; `null`: not known. The field is required.
        #[serde(deserialize_with = "Option::deserialize")]
        title: Option<SourceText>,
        /// Next entries.
        videos: ListedVideos,
        /// Length of the whole playlist, private, deleted and too long
        /// videos included.
        total: u32,
        /// Is the answer over with this part?
        last: bool,
    },
    /// `describe`, `search` or `list` failed.
    Failed {
        /// Request.
        request_id: RequestId,
        /// Why.
        reason: CompanionFailure,
    },
    /// Answer to `open`: the frames can be asked for.
    Opened {
        /// Piece of music.
        stream: StreamId,
        /// Its duration.
        duration_ms: PlaybackDuration,
    },
    /// Answer to a `read` that reaches the end of the piece, after its last
    /// frames.
    End {
        /// Piece of music.
        stream: StreamId,
        /// Number of frames of the piece: the rank after the last one.
        frames: MusicFrameIndex,
    },
    /// `open` failed, or the piece broke on the way: nothing more is sent.
    StreamFailed {
        /// Piece of music.
        stream: StreamId,
        /// Why.
        reason: CompanionFailure,
    },
}

impl Serialize for FromCompanion {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Self::serialize(self, serializer)
    }
}

/// Strict (F622): the server refuses what it does not know.
impl<'de> Deserialize<'de> for FromCompanion {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        only_known(Self::deserialize(deserializer)?).map_err(D::Error::custom)
    }
}
