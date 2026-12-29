//! Webcams at the place of their owners' photo in the call view (F478, F481):
//! large, or in the small row above the watched shares, which has nobody else. One that is hidden, or
//! that cannot be shown, gives the photo back, with what to do about it; so
//! does one that is shown elsewhere, over the share of its owner for example
//! ([`super::bubble`]).

use disvoice_protocol::{ChannelId, UserId, VideoKind};

use super::mosaic::seat_tile;
use super::{TileView, ViewerView};
use crate::app::intent::VideoIntent;
use crate::app::model::AppModel;
use crate::app::model::share_viewer::ViewerPlace;
use crate::app::states::ServerStates;
use crate::i18n::{WebcamLabel, WebcamText};
use crate::media::VideoId;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Webcam of a participant who has theirs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatView {
    /// Whose.
    pub user: UserId,
    /// What takes their place.
    pub face: SeatFace,
}

/// What is at the place of a participant whose webcam is on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SeatFace {
    /// Its picture, in a rectangle instead of the photo.
    Picture(Box<TileView>),
    /// The photo: the webcam is hidden, or cannot be shown.
    Photo(SeatNoteView),
}

/// Why a webcam that is on is not seen, and how to see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatNoteView {
    /// "Webcam cannot be shown", in short; `None`: I hid it.
    pub problem: Option<String>,
    /// The same with its reason, or what the button does.
    pub hint: String,
    /// The button, "Show the webcam" or "Try again", and what it does; `None`:
    /// nothing can be done here.
    pub button: Option<(String, VideoIntent)>,
}

/// Button that hides or shows the webcams of all the others (F478).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebcamsButtonView {
    /// "Hide the webcams" or "Show the webcams".
    pub label: String,
    /// Are some shown, or to be?
    pub shown: bool,
    /// What a click sends.
    pub intent: VideoIntent,
}

/// The webcams of the call view, those of its room.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WebcamsView {
    /// One per participant whose webcam is on, by the order they were turned
    /// on. Without one, a participant has their photo.
    pub seats: Vec<SeatView>,
    /// Everyone whose webcam is on, wherever it is seen, or not seen yet: those
    /// the small row above a watched video keeps (F481).
    pub on: Vec<UserId>,
    /// Hides or shows those of the others; absent when none is on.
    pub button: Option<WebcamsButtonView>,
}

impl WebcamsView {
    /// What is at the place of this participant; `None`: their photo.
    pub fn seat(&self, user: UserId) -> Option<&SeatFace> {
        let mut seats = self.seats.iter();
        seats.find(|seat| seat.user == user).map(|seat| &seat.face)
    }

    /// Is a webcam seen? The places are then as large as the room allows.
    pub fn any_picture(&self) -> bool {
        self.pictures().next().is_some()
    }

    /// Those whose picture is to be painted, or would be without what covers
    /// the main window.
    pub(super) fn pictures(&self) -> impl Iterator<Item = &TileView> {
        self.seats.iter().filter_map(|seat| match &seat.face {
            SeatFace::Picture(tile) => Some(&**tile),
            SeatFace::Photo(_) => None,
        })
    }
}

/// Videos the webcams of the call view are drawn from.
#[derive(Clone, Copy)]
pub(super) struct Seated<'a> {
    /// Those received.
    pub(super) viewers: &'a [ViewerView],
    /// Mine (F480).
    pub(super) own: Option<&'a ViewerView>,
    /// The root paints something over the main window.
    pub(super) covered: bool,
}

/// The webcams of the voice room `place`, once one is linked to it.
pub(super) fn view(
    model: &AppModel,
    (state, states): (&ServerState, &dyn ServerStates),
    place: (ServerId, ChannelId),
    videos: Seated<'_>,
) -> WebcamsView {
    if model.voice_place(states) != Some(place) {
        return WebcamsView::default();
    }
    let me = state.user_id();
    let on = state.webcams().iter();
    let on = on.filter(|webcam| webcam.channel_id == place.1);
    let on: Vec<_> = on.map(|webcam| webcam.user_id).collect();
    let seats = on.iter().filter_map(|user| {
        let face = face(model, (*user, me), videos)?;
        Some(SeatView { user: *user, face })
    });
    WebcamsView {
        seats: seats.collect(),
        button: button(model, on.iter().copied().filter(|user| *user != me), me),
        on,
    }
}

fn face(model: &AppModel, (user, me): (UserId, UserId), videos: Seated<'_>) -> Option<SeatFace> {
    let lang = model.lang();
    let text = |label: WebcamLabel| label.text(lang).to_owned();
    let video = VideoId::webcam(user);
    let again = |label| Some((text(label), VideoIntent::Watch(video)));
    if model.share.webcams.hidden(user, me) {
        return Some(SeatFace::Photo(SeatNoteView {
            problem: None,
            hint: text(WebcamLabel::Show),
            button: again(WebcamLabel::Show),
        }));
    }
    let shown = if user == me {
        videos.own
    } else {
        videos.viewers.iter().find(|viewer| viewer.video == video)
    };
    if let Some(viewer) = shown {
        // Over the share of the same person, large, or in a window of its own:
        // it is not here.
        if model.share.watched.carrier(video).is_some() {
            return None;
        }
        let tile = seat_tile(viewer, videos.covered)?;
        return Some(SeatFace::Picture(Box::new(tile)));
    }
    // Mine is on its way, or films from elsewhere.
    let why = (user != me).then(|| model.webcam_failure(user)).flatten()?;
    let reason = why.text(lang).to_owned();
    Some(SeatFace::Photo(SeatNoteView {
        problem: Some(text(WebcamLabel::NotShown)),
        hint: WebcamText::NotShown(reason).text(lang),
        button: again(WebcamLabel::Retry).filter(|_| model.share.can_watch),
    }))
}

fn button(
    model: &AppModel,
    others: impl Iterator<Item = UserId>,
    me: UserId,
) -> Option<WebcamsButtonView> {
    let mut others = others.peekable();
    others.peek()?;
    let shown = others.any(|user| !model.share.webcams.hidden(user, me));
    let (label, intent) = if shown {
        (WebcamLabel::HideAll, VideoIntent::HideWebcams)
    } else {
        (WebcamLabel::ShowAll, VideoIntent::ShowWebcams)
    };
    Some(WebcamsButtonView {
        label: label.text(model.lang()).to_owned(),
        shown,
        intent,
    })
}

impl ViewerView {
    /// Is it small, at the place of its owner's photo in the call view or over
    /// their share, with something under it until its picture comes? Not in
    /// fullscreen, even if it keeps its place in the call view.
    pub fn seated(&self) -> bool {
        !self.has_tile() && self.place == ViewerPlace::Call
    }

    /// In the call view, has it a tile of the mosaic? Otherwise its place is
    /// that of its owner's photo.
    pub(super) fn has_tile(&self) -> bool {
        self.video.kind == VideoKind::Share || self.large
    }
}
