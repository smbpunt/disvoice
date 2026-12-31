//! Rules of the music and videos at the listener's (F522 to F536), pure
//! logic: the position to show, what is heard, who controls and what may be
//! asked ([`rules`]), where the player goes, and what a player must be ordered
//! to stay with the others ([`viewer`]), the sound of that player ([`sound`]) and
//! the bar of its fullscreen ([`bar`]). What plays or not is not decided here
//! but in [`super::video_plan`], for the player as for the other videos.

mod address;
mod bar;
mod control;
mod layout;
mod position;
mod reorder;
mod rules;
mod sound;
mod stage;
mod viewer;
mod volume;

pub(crate) use address::{note_address, note_title};
pub use bar::BarShown;
pub(crate) use bar::{BarNeeded, FullscreenBar};
pub(crate) use control::{Control, Controller, control};
pub use layout::Neighbours;
pub(crate) use position::{changes_in, drawn, position, sent, wait_left};
pub use reorder::DropSide;
pub(crate) use reorder::{drop_side, moved};
pub(crate) use rules::ChannelFacts;
pub use rules::PlaybackRefusal;
pub(crate) use sound::{OnAir, ViewerSound};
pub use stage::{PlayerFill, StageLayout, StageRoom, StageRow, stage_layout};
pub(crate) use viewer::{Following, Out, Viewer};
