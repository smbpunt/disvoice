//! YouTube addresses (F515): the identifier of a video or of a playlist, and
//! the reading of a link, shared by the client and the server. Only the
//! identifier goes further than here: no link is ever asked for as received.

use crate::constants::{MAX_PLAYLIST_ID_CHARS, VIDEO_ID_CHARS};
use crate::types::text::{Alphabet, BoundedText, Edges, Lines, TextRule};

/// Rule of [`VideoId`]: exactly 11 characters among `A-Z a-z 0-9 _ -`.
#[derive(Debug)]
pub enum VideoIdRule {}
impl TextRule for VideoIdRule {
    const FIELD: &'static str = "video_id";
    const MIN_CHARS: usize = VIDEO_ID_CHARS;
    const MAX_CHARS: usize = VIDEO_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Opaque;
}

/// Identifier of a YouTube video. It can start with `-`: a command line
/// takes it inside an address, never alone.
pub type VideoId = BoundedText<VideoIdRule>;

/// Rule of [`PlaylistId`]: 1 to 64 characters among `A-Z a-z 0-9 _ -`, not
/// starting with `RD`.
#[derive(Debug)]
pub enum PlaylistIdRule {}
impl TextRule for PlaylistIdRule {
    const FIELD: &'static str = "playlist_id";
    const MIN_CHARS: usize = 1;
    const MAX_CHARS: usize = MAX_PLAYLIST_ID_CHARS;
    const LINES: Lines = Lines::Single;
    const EDGES: Edges = Edges::Trimmed;
    const ALPHABET: Alphabet = Alphabet::Playlist;
}

/// Identifier of a YouTube playlist. Same warning as [`VideoId`]. A mix
/// (`RD…`) is refused: YouTube makes it up for each person, without end.
pub type PlaylistId = BoundedText<PlaylistIdRule>;

/// What a YouTube link designates (F515).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum YoutubeLink {
    /// One video, even when the link also names a playlist.
    Video(VideoId),
    /// A playlist.
    Playlist(PlaylistId),
}

/// Why a text is not a link to launch (F515).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkRefusal {
    /// Not a link: a title to search for.
    NotALink,
    /// A link to another site.
    OtherSite,
    /// A link to YouTube that designates neither a video nor a playlist: a
    /// channel, a search, a damaged identifier.
    NothingToPlay,
}

/// Hosts whose path says what to play.
const LONG_HOSTS: [&str; 4] = [
    "youtube.com",
    "www.youtube.com",
    "m.youtube.com",
    "music.youtube.com",
];

/// Host of the short links, whose path is the identifier.
const SHORT_HOST: &str = "youtu.be";

impl YoutubeLink {
    /// Reads a link, `http` or `https`, or without a scheme when it starts
    /// with a host of YouTube. The start time is ignored. The host must be
    /// written alone: no user name, no port.
    pub fn parse(text: &str) -> Result<Self, LinkRefusal> {
        let text = text.trim();
        let (rest, unknown_host) = match after_scheme(text) {
            Some(rest) => (rest, LinkRefusal::OtherSite),
            None => (text, LinkRefusal::NotALink),
        };
        let (host, address) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let is = |known: &str| host.eq_ignore_ascii_case(known);
        let found = if is(SHORT_HOST) {
            short_link(address)
        } else if LONG_HOSTS.into_iter().any(is) {
            long_link(address)
        } else {
            return Err(unknown_host);
        };
        found.ok_or(LinkRefusal::NothingToPlay)
    }
}

/// What follows `http://` or `https://`, in any case.
fn after_scheme(text: &str) -> Option<&str> {
    ["https://", "http://"].into_iter().find_map(|scheme| {
        let start = text.get(..scheme.len())?;
        start
            .eq_ignore_ascii_case(scheme)
            .then(|| &text[scheme.len()..])
    })
}

/// `youtu.be/<id>`.
fn short_link(address: &str) -> Option<YoutubeLink> {
    match segments(split_address(address).0).as_slice() {
        [id] => video(id),
        _ => None,
    }
}

/// `watch?v=<id>`, `shorts/<id>`, `live/<id>`, `embed/<id>` and
/// `playlist?list=<id>`.
fn long_link(address: &str) -> Option<YoutubeLink> {
    let (path, query) = split_address(address);
    let playlist = || {
        let id = PlaylistId::new(parameter(query, "list")?).ok()?;
        Some(YoutubeLink::Playlist(id))
    };
    match segments(path).as_slice() {
        ["watch"] => video(parameter(query, "v")?),
        ["playlist"] => playlist(),
        // Two words of 11 characters that are no identifier: the player of a
        // playlist, and that of the live stream of a channel.
        ["embed", "videoseries"] => playlist(),
        ["embed", "live_stream"] => None,
        ["shorts" | "live" | "embed", id] => video(id),
        _ => None,
    }
}

fn video(id: &str) -> Option<YoutubeLink> {
    VideoId::new(id).ok().map(YoutubeLink::Video)
}

/// Path and query of what follows the host, without the fragment.
fn split_address(address: &str) -> (&str, &str) {
    let end = address.find('#').unwrap_or(address.len());
    let address = &address[..end];
    address.split_once('?').unwrap_or((address, ""))
}

/// Segments of a path, one closing `/` allowed.
fn segments(path: &str) -> Vec<&str> {
    let path = path.strip_prefix('/').unwrap_or(path);
    path.strip_suffix('/').unwrap_or(path).split('/').collect()
}

/// First value of this parameter, as written: an identifier has nothing to
/// encode.
fn parameter<'a>(query: &'a str, name: &str) -> Option<&'a str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}
