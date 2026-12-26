//! Second connection of the server: the music program (F545 to F551), a
//! program apart that runs `yt-dlp` for all the channels. It opens a
//! WebSocket on [`COMPANION_PATH`](crate::COMPANION_PATH), on the same port
//! as the clients, with messages of its own: a member can send none of them,
//! and the program none of those of a member. It receives neither message,
//! nor nickname, nor channel name: identifiers of videos and texts of
//! searches only.
//!
//! The server says `hello`, the program answers `auth`, the server
//! `accepted` or `refused`. From then on the server asks and the program
//! answers; the frames of the music are the only binary messages.

mod auth;
mod block;
mod messages;
mod values;

pub use auth::{COMPANION_AUTH_DOMAIN, CompanionAuth, companion_auth_payload};
pub use block::{MusicBlock, MusicBlockError, MusicFrame};
pub use messages::{FromCompanion, ToCompanion};
pub use values::{
    BlockLength, BlockLengthRule, CompanionFailure, CompanionFault, CompanionHealth,
    CompanionRefusal, CompanionVersion, CompanionVersionRule, FoundVideo, FoundVideos,
    FoundVideosRule, ListedVideo, ListedVideos, ListedVideosRule, MusicFrameIndex,
    MusicFrameIndexRule, SourceText, SourceTextRule, StreamId,
};

#[cfg(test)]
mod tests;
