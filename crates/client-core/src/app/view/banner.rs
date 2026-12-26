//! What a voice channel plays, on screen: its mark among the participants
//! (F527), its banner and its queue (F528).

use std::time::Duration;

use disvoice_protocol::{ChannelId, PlaybackEntry, PlaybackMedia, PlaybackSpeed, PlaybackState};

use super::super::intent::{Intent, PlaybackOrder, SharedSlider, Slider};
use super::super::model::AppModel;
use super::super::model::playback::sees_queue;
use super::super::playback::{ChannelFacts, drawn};
use super::super::sliders;
use super::super::states::ServerStates;
use super::playback::clock;
use super::{SliderView, panels};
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
/// neither counted nor clickable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayingView {
    /// Its pictogram.
    pub kind: PlayingKind,
    /// "Musique" or "Vidéo".
    pub label: String,
    /// Title on YouTube.
    pub title: String,
}

/// Banner of what a voice channel plays (F528). It never goes over a video:
/// whoever draws a player gives it a place of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackBannerView {
    /// Title and kind.
    pub playing: PlayingView,
    /// "Demandé par …".
    pub requester: String,
    /// "En attente", "Chargement…", "En pause"; nothing while it plays.
    pub state: Option<String>,
    /// Time elapsed, then the length once known: "1:23 / 3:32".
    pub time: String,
    /// Progress bar, once the length is known.
    pub progress: Option<SharedSliderView>,
    /// Buttons of whoever controls the item (F522); absent for the others.
    pub controls: Option<PlaybackControlsView>,
    /// Common volume.
    pub common_volume: Option<SharedSliderView>,
    /// My own volume; absent for a channel where I am not.
    pub my_volume: Option<SliderView>,
    /// Opens or closes the queue: how many wait, and the action. Absent at the
    /// top of the queue itself.
    pub queue: Option<QueueButtonView>,
}

/// A slider that holds for everyone: the progress bar, the common volume.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedSliderView {
    /// Place and text; what a click or a drag sends.
    pub slider: SliderView,
    /// Can it be moved (F522)? Otherwise it is only read.
    pub movable: bool,
}

/// Buttons on what plays, for everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaybackControlsView {
    /// It is paused: the first button plays it again.
    pub paused: bool,
    /// Pause, or play again.
    pub toggle: (String, Intent),
    /// "Suivant".
    pub next: (String, Intent),
    /// Speeds of a video, side by side: a list that opens would pause the
    /// player it could cover (F533). Empty for music.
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

/// Button of the queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueButtonView {
    /// "File d'attente".
    pub label: String,
    /// Items that wait; nothing at zero.
    pub count: Option<String>,
    /// The queue is open.
    pub open: bool,
    /// Opens or closes it.
    pub intent: Intent,
}

/// The queue of a voice channel, in the right column (F528).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueView {
    /// "File d'attente".
    pub title: String,
    /// Name of the voice channel.
    pub channel: String,
    /// Closes the queue.
    pub close: Intent,
    /// What plays, unless the call view already shows it.
    pub banner: Option<Box<PlaybackBannerView>>,
    /// What waits, in order.
    pub items: Vec<QueueItemView>,
    /// Said in place of the items: nothing waits, or the queue is awaited.
    pub note: Option<String>,
}

/// An item that waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItemView {
    /// Its number, the one of `!remove`, from 1.
    pub number: usize,
    /// Title and kind.
    pub playing: PlayingView,
    /// Who asked for it, and its length once known.
    pub details: String,
    /// "Retirer", for whoever controls it.
    pub remove: Option<(String, Intent)>,
}

/// What this channel plays, for the list of the channels and the call view.
pub(super) fn playing(state: &ServerState, channel: ChannelId, lang: Lang) -> Option<PlayingView> {
    let playing = state.playing(channel)?;
    Some(item(&playing.entry, lang))
}

fn item(entry: &PlaybackEntry, lang: Lang) -> PlayingView {
    let label = match entry.media {
        PlaybackMedia::Music => PlaybackLabel::Music,
        PlaybackMedia::Video => PlaybackLabel::Video,
    };
    PlayingView {
        kind: PlayingKind::of(entry.media),
        label: label.text(lang).to_owned(),
        title: entry.title.to_string(),
    }
}

/// Banner of this channel; `None` when nothing plays.
pub(super) fn banner(
    model: &AppModel,
    states: &dyn ServerStates,
    (server, channel): (ServerId, ChannelId),
) -> Option<PlaybackBannerView> {
    let state = states.state(server)?;
    let playing = state.playing(channel)?;
    let lang = model.lang();
    let entry = &playing.entry;
    let mine = ChannelFacts::of(state, channel).controls(entry);
    let place = (server, channel);
    let requester = PlaybackText::RequestedBy(entry.requester.nickname.to_string());
    let progress = shared(model, states, SharedSlider::Position(server, channel));
    let time = time(model, playing, progress.as_ref());
    Some(PlaybackBannerView {
        playing: item(entry, lang),
        requester: requester.text(lang),
        state: state_label(
            playing.clock.clock.state,
            entry.media,
            state.voice_participants(channel).is_empty(),
        )
        .map(|label| label.text(lang).to_owned()),
        progress: progress.map(|slider| SharedSliderView {
            slider: SliderView {
                value: time.clone(),
                ..slider
            },
            movable: mine,
        }),
        time,
        controls: mine.then(|| controls(model, playing, place)),
        common_volume: shared(model, states, SharedSlider::Volume(server, channel)).map(|slider| {
            SharedSliderView {
                slider,
                movable: mine,
            }
        }),
        my_volume: (states.active_voice() == Some(place)).then(|| {
            let label = PlaybackLabel::MyVolume.text(lang);
            panels::slider(model, Slider::PlaybackVolume, label)
        }),
        queue: queue_button(model, state, place),
    })
}

/// A slider that holds for everyone, where it is held or where the server
/// says.
fn shared(model: &AppModel, states: &dyn ServerStates, shared: SharedSlider) -> Option<SliderView> {
    let value = model.shared_value(shared, states)?;
    let slider = Slider::Shared(shared);
    let label = match shared {
        SharedSlider::Volume(..) => PlaybackLabel::CommonVolume,
        SharedSlider::Position(..) => PlaybackLabel::Progress,
    };
    Some(SliderView {
        slider,
        label: label.text(model.lang()).to_owned(),
        value: sliders::text_in(slider, value, model.lang()),
        permille: sliders::permille_of(slider, value),
    })
}

/// "1:23 / 3:32": under the pointer while the bar is held.
fn time(model: &AppModel, playing: &PlayingNow, progress: Option<&SliderView>) -> String {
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
    match length {
        Some(length) => format!("{} / {}", clock(here), clock(length)),
        None => clock(here),
    }
}

/// Music that waits lost its program (F549), unless nobody is left to hear it
/// (F525).
fn state_label(state: PlaybackState, media: PlaybackMedia, empty: bool) -> Option<PlaybackLabel> {
    match state {
        PlaybackState::Waiting => Some(match media {
            PlaybackMedia::Music if !empty => PlaybackLabel::Resuming,
            PlaybackMedia::Music | PlaybackMedia::Video => PlaybackLabel::Waiting,
        }),
        PlaybackState::Loading => Some(PlaybackLabel::Loading),
        PlaybackState::Paused => Some(PlaybackLabel::Paused),
        PlaybackState::Playing => None,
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
            order(PlaybackOrder::Skip(entry)),
        ),
        speeds: match playing.entry.media {
            PlaybackMedia::Video => PlaybackSpeed::ALL
                .into_iter()
                .map(|speed| SpeedView {
                    label: speed_label(speed, lang),
                    hint: PlaybackLabel::Speed.text(lang).to_owned(),
                    chosen: speed == playing.clock.clock.speed,
                    intent: order(PlaybackOrder::SetSpeed(entry, speed)),
                })
                .collect(),
            PlaybackMedia::Music => Vec::new(),
        },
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

fn queue_button(
    model: &AppModel,
    state: &ServerState,
    (server, channel): (ServerId, ChannelId),
) -> Option<QueueButtonView> {
    if !sees_queue(state, channel) {
        return None;
    }
    let open = model.side.shown.queue() == Some((server, channel));
    let order = if open {
        PlaybackOrder::CloseQueue
    } else {
        PlaybackOrder::OpenQueue
    };
    let waiting = state
        .playback_queue(channel)
        .map_or(0, |queue| queue.entries.len());
    Some(QueueButtonView {
        label: PlaybackLabel::Queue.text(model.lang()).to_owned(),
        count: (waiting > 0).then(|| waiting.to_string()),
        open,
        intent: Intent::PlaybackOrder(server, channel, order),
    })
}

/// The queue open in the right column of this server.
pub(super) fn queue(
    model: &AppModel,
    states: &dyn ServerStates,
    (server, channel): (ServerId, ChannelId),
) -> Option<QueueView> {
    let state = states.state(server)?;
    let info = state.channel(channel)?;
    let lang = model.lang();
    let facts = ChannelFacts::of(state, channel);
    let known = state.playback_queue(channel).is_some();
    let items = facts.queue.iter().zip(1..).map(|(entry, number)| {
        let remove = Intent::PlaybackOrder(server, channel, PlaybackOrder::Remove(entry.entry_id));
        QueueItemView {
            number,
            playing: item(entry, lang),
            details: details(entry, lang),
            remove: facts
                .controls(entry)
                .then(|| (PlaybackLabel::Remove.text(lang).to_owned(), remove)),
        }
    });
    // In the call view of this channel, it would be there twice.
    let place = Some((server, channel));
    let here = model.banner_places(states)[1] == place;
    let banner = here
        .then(|| banner(model, states, (server, channel)))
        .flatten();
    Some(QueueView {
        title: PlaybackLabel::Queue.text(lang).to_owned(),
        channel: info.name.to_string(),
        close: Intent::PlaybackOrder(server, channel, PlaybackOrder::CloseQueue),
        banner: banner.map(|banner| {
            Box::new(PlaybackBannerView {
                queue: None,
                ..banner
            })
        }),
        note: match (known, facts.queue.is_empty()) {
            (false, _) => Some(PlaybackLabel::Loading.text(lang).to_owned()),
            (true, true) => Some(PlaybackLabel::QueueEmpty.text(lang).to_owned()),
            (true, false) => None,
        },
        items: items.collect(),
    })
}

/// "Demandé par Alice · 3:32".
fn details(entry: &PlaybackEntry, lang: Lang) -> String {
    let by = PlaybackText::RequestedBy(entry.requester.nickname.to_string()).text(lang);
    match entry.duration_ms {
        Some(length) => format!("{by} · {}", clock(Duration::from_millis(length.get()))),
        None => by,
    }
}
