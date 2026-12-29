//! Call view (F181) and online members (F183), as the interface
//! draws them.

use disvoice_protocol::{ChannelId, UserId, VideoKind};

use super::{
    MosaicView, MusicLostView, ParticipantView, PlaybackBannerView, PlayingView, TileView,
    WatchView, WebcamsView,
};
use crate::app::intent::{CardTarget, Intent};
use crate::app::model::photos::PhotoKey;
use crate::app::monogram::Monogram;

/// Call view: the voice room one is in, its participants large
/// (F181), or small above the watched shares (F185). The room's chat
/// opens through a button, which sends `Intent::SelectChannel(channel)`
/// (F184).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallView {
    /// Salon vocal.
    pub channel: ChannelId,
    /// Room name.
    pub title: String,
    /// Nombre de participants.
    pub count: String,
    /// Participants, with the ring of who speaks, the microphone and headset
    /// pictograms and the state under the name; a click opens the card.
    pub participants: Vec<ParticipantView>,
    /// Videos watched in the call view (F185, F461): they take the place of
    /// the avatars, with a small row above ([`Self::row`]).
    /// Absent: avatars large.
    pub mosaic: Option<MosaicView>,
    /// Webcams at the place of the photos (F478, F481).
    pub webcams: WebcamsView,
    /// What the room plays, music then video, beside the participants and not
    /// among them: it is not counted (F527).
    pub playing: Vec<PlayingView>,
    /// What the bar of the video (F528) and the banner of the music say, each at
    /// a place of its own, never over a video; the video alone while it is
    /// watched here.
    pub banners: Vec<PlaybackBannerView>,
    /// Its video, for me: "Watch", or the player (F530 to F538).
    pub watch: Option<WatchView>,
    /// The music of the room was lost (F549), in a strip of its own too.
    pub music_lost: Option<MusicLostView>,
}

impl CallView {
    /// The small row above the videos: while a share is shown or a video is
    /// watched, only those whose webcam is on (F481), so perhaps nobody; above
    /// a webcam alone, large (F479), everyone.
    pub fn row(&self) -> impl Iterator<Item = &ParticipantView> {
        let all = !self.keeps_webcams_only();
        let people = self.participants.iter();
        people.filter(move |one| all || self.webcams.on.contains(&one.user))
    }

    /// What the room plays, in that row: only where everyone is.
    pub fn row_playing(&self) -> &[PlayingView] {
        if self.keeps_webcams_only() {
            &[]
        } else {
            &self.playing
        }
    }

    fn keeps_webcams_only(&self) -> bool {
        let share = |tile: &TileView| tile.viewer.video.kind == VideoKind::Share;
        let mosaic = self.mosaic.as_ref();
        self.seats_the_player()
            || mosaic.is_some_and(|one| one.mine.is_some() || one.tiles.iter().any(share))
    }
}

/// Online members column (F183). The protocol does not give the
/// offline members: they are not there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MembersView {
    /// « En ligne · {n} ».
    pub title: String,
    /// Membres en ligne, par pseudo.
    pub members: Vec<MemberView>,
}

/// Membre en ligne (F183).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberView {
    /// User.
    pub user: UserId,
    /// Their card, opened by a click (F306).
    pub card: CardTarget,
    /// Nickname.
    pub name: String,
    /// Initials and tint of their avatar (F160).
    pub monogram: Monogram,
    /// Their picture, once in memory (F300).
    pub photo: Option<PhotoKey>,
    /// "In voice · {room}" if they are in a voice room.
    pub activity: Option<String>,
    /// Status shown by their badge (F285): the one the server gives, mine
    /// being my status of the moment ("Invisible" only for me).
    pub status: disvoice_protocol::Status,
    /// The menu of a right click, to the manager of a displayed group
    /// (F380); `None` for anyone else, and on myself.
    pub menu: Option<MemberMenuView>,
}

/// The menu of a participant of a group (F380).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberMenuView {
    /// The right click on the participant.
    pub open: Intent,
    /// « Retirer du groupe », while the menu is open on them.
    pub remove: Option<(String, Intent)>,
}
