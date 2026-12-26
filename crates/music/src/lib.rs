//! Music program of Disvoice (F545 to F551): a program apart, optional, that
//! runs `yt-dlp` for all the channels of one server. It opens a connection to
//! the server, proves its key, then answers requests: a video, a search, a
//! playlist. It knows neither members, nor channels, nor messages.
//!
//! - [`link`]: the connection to the server, always reopened;
//! - [`Extractor`]: what the program knows how to ask YouTube;
//! - [`ytdlp`]: the real extractor, one bounded process per request.

#[cfg(not(unix))]
compile_error!("disvoice-music runs `yt-dlp` in groups of processes: Unix only");

mod extractor;
mod key;
pub mod link;
mod settings;
pub mod ytdlp;

pub use extractor::{Description, Extractor, Listing};
pub use key::{CompanionKey, KEY_FILE, KeyError};
pub use settings::{Engine, EngineKind, ServerAddress, SettingError};
