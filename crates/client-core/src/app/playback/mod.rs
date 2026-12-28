//! Rules of the music and videos at the listener's (F522 to F536), pure
//! logic: the position to show, what is heard, who controls and what may be
//! asked ([`rules`]), where the player goes, and what a player must be ordered
//! to stay with the others ([`viewer`]). What plays or not is not decided here
//! but in [`super::video_plan`], for the player as for the other videos.

mod address;
mod control;
mod layout;
mod position;
mod rules;
mod stage;
mod viewer;
mod volume;

pub(crate) use address::{note_address, note_title};
pub(crate) use control::{Control, control};
pub use layout::Neighbours;
pub(crate) use position::{drawn, moves_in, position, sent};
pub(crate) use rules::ChannelFacts;
pub use rules::PlaybackRefusal;
pub use stage::{StageLayout, StageRoom, StageRow, stage_layout};
pub(crate) use viewer::{Following, Out, Viewer};
pub(crate) use volume::{Heard, ListenVolume, heard_level};
