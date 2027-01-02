//! What a voice channel plays, on screen: its mark in the list of the channels
//! (F527), and what the bar of its video says (F528). The music is on its card
//! ([`super::music_card`]), which draws its progress like here.

use std::fmt;
use std::time::Duration;

use disvoice_protocol::{ChannelId, PlaybackEntry, PlaybackMedia, PlaybackSpeed, PlaybackState};

use super::super::intent::{Intent, PlaybackOrder, SharedSlider, Slider};
use super::super::model::AppModel;
use super::super::playback::{ChannelFacts, drawn};
use super::super::sliders;
use super::super::states::ServerStates;
use super::SliderView;
use super::playback::clock;
use super::queue::{self, QueueButtonView};
use crate::i18n::{Lang, PlaybackLabel, PlaybackText};
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::playback::PlayingNow;

/// Music or video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlayingKind {
    /// Heard, without a picture.
    Music,
    /// To be watched.
    Video,
}

impl PlayingKind {
    /// That of this media.
    pub(super) fn of(media: PlaybackMedia) -> Self {
        match media {
            PlaybackMedia::Music => Self::Music,
            PlaybackMedia::Video => Self::Video,
        }
    }
}

/// What a voice channel plays, among its participants (F527): not a person,
/// never counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayingView {
    /// Its pictogram.
    pub kind: PlayingKind,
    /// "Musique" or "Vidéo".
    pub label: String,
    /// Title on YouTube.
    pub title: String,
}

/// Banner of the video of a voice channel (F528). It never goes over a video:
/// whoever draws a player gives it a place of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackBannerView {
    /// Title and kind.
    pub playing: PlayingView,
    /// "Demandé par …".
    pub requester: String,
    /// "En attente", "Chargement…", "En pause"; nothing while it plays.
    pub state: Option<String>,
    /// Time elapsed, and the length once known.
    pub time: TimeView,
    /// Progress bar, once the length is known.
    pub progress: Option<SharedSliderView>,
    /// Buttons of whoever controls the item (F522); absent for the others.
    pub controls: Option<PlaybackControlsView>,
    /// Opens or closes its queue: how many wait, and the action. Absent at the
    /// top of the queue itself.
    pub queue: Option<QueueButtonView>,
}

/// Where an item is: on both sides of the progress bar, or "1:23 / 3:32".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeView {
    /// "1:23".
    pub elapsed: String,
    /// "3:32", once known.
    pub length: Option<String>,
}

impl fmt::Display for TimeView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.length {
            Some(length) => write!(f, "{} / {length}", self.elapsed),
            None => f.write_str(&self.elapsed),
        }
    }
}

/// A slider that holds for everyone: the progress bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedSliderView {
    /// Place and text; what a click or a drag sends.
    pub slider: SliderView,
    /// Can it be moved (F522)? Otherwise it is only read.
    pub movable: bool,
}

/// Buttons on the video that plays, for everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackControlsView {
    /// It is paused: the first button plays it again.
    pub paused: bool,
    /// Pause, or play again.
    pub toggle: (String, Intent),
    /// "Suivant".
    pub next: (String, Intent),
    /// Speeds of a video, side by side: a list that opens would pause the
    /// player it could cover (F533).
    pub speeds: Vec<SpeedView>,
}

/// One speed (F523).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpeedView {
    /// "×1,25".
    pub label: String,
    /// What it does, for everyone.
    pub hint: String,
    /// The one that applies.
    pub chosen: bool,
    /// Chooses it.
    pub intent: Intent,
}

/// The video of this channel, for the list of the channels: watched or not, it
/// is nowhere else among the participants (F527).
pub(super) fn video(state: &ServerState, channel: ChannelId, lang: Lang) -> Option<PlayingView> {
    let playing = state.playing(channel, PlaybackMedia::Video)?;
    Some(item((playing.media, &playing.entry), lang))
}

pub(super) fn item((media, entry): (PlaybackMedia, &PlaybackEntry), lang: Lang) -> PlayingView {
    let label = match media {
        PlaybackMedia::Music => PlaybackLabel::Music,
        PlaybackMedia::Video => PlaybackLabel::Video,
    };
    PlayingView {
        kind: PlayingKind::of(media),
        label: label.text(lang).to_owned(),
        title: entry.title.to_string(),
    }
}

/// What the bar of the call view says of its video.
pub(super) fn in_call(model: &AppModel, states: &dyn ServerStates) -> Option<PlaybackBannerView> {
    banner(model, states, model.video_in_call(states)?)
}

/// Banner of the video of a channel; `None` when it plays none.
pub(super) fn banner(
    model: &AppModel,
    states: &dyn ServerStates,
    place: (ServerId, ChannelId),
) -> Option<PlaybackBannerView> {
    let (server, channel) = place;
    let state = states.state(server)?;
    let media = PlaybackMedia::Video;
    let playing = state.playing(channel, media)?;
    let lang = model.lang();
    let entry = &playing.entry;
    let mine = ChannelFacts::of(state, channel).controls(entry);
    let (time, progress) = progress(model, states, (place, playing), mine);
    Some(PlaybackBannerView {
        playing: item((media, entry), lang),
        requester: requester(entry, lang),
        state: state_label(playing.clock.clock.state).map(|label| label.text(lang).to_owned()),
        progress,
        time,
        controls: mine.then(|| controls(model, playing, place)),
        queue: queue::button(model, state, (place, media)),
    })
}

/// "Demandé par …".
pub(super) fn requester(entry: &PlaybackEntry, lang: Lang) -> String {
    PlaybackText::RequestedBy(entry.requester.nickname.to_string()).text(lang)
}

/// The time of this item, and its bar once its length is known.
pub(super) fn progress(
    model: &AppModel,
    states: &dyn ServerStates,
    ((server, channel), playing): ((ServerId, ChannelId), &PlayingNow),
    movable: bool,
) -> (TimeView, Option<SharedSliderView>) {
    let position = SharedSlider::Position(server, channel, playing.media);
    let bar = shared(model, states, position);
    let time = time(model, playing, bar.as_ref());
    let value = time.to_string();
    let progress = bar.map(|slider| SharedSliderView {
        slider: SliderView { value, ..slider },
        movable,
    });
    (time, progress)
}

/// A slider that holds for everyone, where it is held or where the server
/// says.
fn shared(model: &AppModel, states: &dyn ServerStates, shared: SharedSlider) -> Option<SliderView> {
    let value = model.shared_value(shared, states)?;
    let slider = Slider::Shared(shared);
    let label = match shared {
        SharedSlider::Position(..) => PlaybackLabel::Progress,
    };
    Some(SliderView {
        slider,
        label: label.text(model.lang()).to_owned(),
        value: sliders::text_in(slider, value, model.lang()),
        permille: sliders::permille_of(slider, value),
    })
}

/// Under the pointer while the bar is held.
fn time(model: &AppModel, playing: &PlayingNow, progress: Option<&SliderView>) -> TimeView {
    let length = playing
        .entry
        .duration_ms
        .map(|ms| Duration::from_millis(ms.get()));
    let held = progress.filter(|bar| model.slider_value(bar.slider).is_some());
    let here = match (held, length) {
        (Some(bar), Some(length)) => length.mul_f32(f32::from(bar.permille) / 1000.0),
        (Some(_) | None, _) => {
            let now = model.storage.clock.now();
            drawn(&playing.clock, playing.entry.duration_ms, now)
        }
    };
    TimeView {
        elapsed: clock(here),
        length: length.map(clock),
    }
}

/// Nothing while it plays.
pub(super) fn state_label(state: PlaybackState) -> Option<PlaybackLabel> {
    match state {
        PlaybackState::Waiting => Some(PlaybackLabel::Waiting),
        PlaybackState::Loading => Some(PlaybackLabel::Loading),
        PlaybackState::Paused => Some(PlaybackLabel::Paused),
        PlaybackState::Playing | PlaybackState::Unknown => None,
    }
}

fn controls(
    model: &AppModel,
    playing: &PlayingNow,
    (server, channel): (ServerId, ChannelId),
) -> PlaybackControlsView {
    let lang = model.lang();
    let entry = playing.entry.entry_id;
    let order = |order| Intent::PlaybackOrder(server, channel, order);
    let paused = playing.clock.clock.state == PlaybackState::Paused;
    let (label, toggle) = if paused {
        (PlaybackLabel::Resume, PlaybackOrder::Resume(entry))
    } else {
        (PlaybackLabel::Pause, PlaybackOrder::Pause(entry))
    };
    PlaybackControlsView {
        paused,
        toggle: (label.text(lang).to_owned(), order(toggle)),
        next: (
            PlaybackLabel::Next.text(lang).to_owned(),
            order(PlaybackOrder::Skip(playing.media, entry)),
        ),
        speeds: PlaybackSpeed::ALL
            .into_iter()
            .map(|speed| SpeedView {
                label: speed_label(speed, lang),
                hint: PlaybackLabel::Speed.text(lang).to_owned(),
                chosen: speed == playing.clock.clock.speed,
                intent: order(PlaybackOrder::SetSpeed(entry, speed)),
            })
            .collect(),
    }
}

/// "×1,25".
fn speed_label(speed: PlaybackSpeed, lang: Lang) -> String {
    let number = f64::from(speed.percent()) / 100.0;
    let number = match lang {
        Lang::Fr => number.to_string().replace('.', ","),
        Lang::En => number.to_string(),
    };
    format!("\u{d7}{number}")
}
