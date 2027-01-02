//! The music of a voice channel (F527): its mark among the participants, like
//! one more though it is not one, and its card, with the same content wherever
//! it is drawn: near the click, in the right column, at the top of its queue.
//! What holds the music back is said there (F549, F564).

use std::time::Duration;

use disvoice_protocol::{ChannelId, PlaybackHold, PlaybackMedia, PlaybackState};

use super::super::intent::{CardAnchor, Intent, MusicCardIntent, PlaybackOrder, Slider};
use super::super::model::AppModel;
use super::super::model::playback::MusicCard;
use super::super::playback::{ChannelFacts, wait_left};
use super::super::states::ServerStates;
use super::banner::{self, PlayingView, SharedSliderView, TimeView};
use super::member_card::{CardPlacement, place};
use super::playback::clock;
use super::queue::{self, QueueButtonView};
use super::{SliderView, panels};
use crate::i18n::{Lang, PlaybackLabel, PlaybackText};
use crate::servers::ServerId;
use crate::state::ServerState;
use crate::state::playback::PlayingNow;

/// The music among the participants of its channel: "Musique", tagged as a bot,
/// and never counted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicView {
    /// "Musique", and the title.
    pub playing: PlayingView,
    /// Its card is open.
    pub open: bool,
    place: (ServerId, ChannelId),
}

impl MusicView {
    /// What a click there sends: its card opens.
    pub fn opened_from(&self, anchor: CardAnchor) -> Intent {
        let (server, channel) = self.place;
        Intent::MusicCard(MusicCardIntent::Open(server, channel, anchor))
    }
}

/// The card, near the click that opened it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FloatingMusicView {
    /// Where it is drawn.
    pub placement: CardPlacement,
    /// What it shows.
    pub card: MusicCardView,
}

/// What the card shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicCardView {
    /// "Musique", and the title.
    pub playing: PlayingView,
    /// "Demandé par …".
    pub requester: String,
    /// "Chargement…", "En pause", or what holds the music back; nothing while it
    /// plays.
    pub state: Option<String>,
    /// Time elapsed, and the length once known.
    pub time: TimeView,
    /// Progress bar, once the length is known.
    pub progress: Option<SharedSliderView>,
    /// My own volume of the music (F526); absent for a channel where I am not.
    pub volume: Option<SliderView>,
    /// Buttons of whoever controls the music (F522); absent for the others.
    pub controls: Option<MusicControlsView>,
    /// "File"; absent for whoever does not see it, and at the top of the queue
    /// itself.
    pub queue: Option<QueueButtonView>,
    /// Closes the card; absent at the top of the queue, which has its own.
    pub close: Option<Intent>,
}

/// Buttons on the music, for everyone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicControlsView {
    /// "Pause" or "Reprendre".
    pub toggle: MusicToggleView,
    /// "Suivant".
    pub next: (String, Intent),
}

/// "Pause", or "Reprendre", greyed while nothing can play the music again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MusicToggleView {
    /// It is paused: the button plays it again.
    pub paused: bool,
    /// "Pause", "Reprendre" or "Reprendre dans 9:32".
    pub label: String,
    /// What it does, for everyone.
    pub hint: String,
    /// `None`: greyed.
    pub intent: Option<Intent>,
}

/// The mark of the music of this channel, if it plays any.
pub(super) fn mark(
    model: &AppModel,
    state: &ServerState,
    place: (ServerId, ChannelId),
) -> Option<MusicView> {
    let playing = state.playing(place.1, PlaybackMedia::Music)?;
    Some(MusicView {
        playing: banner::item((playing.media, &playing.entry), model.lang()),
        open: model.music_cards().any(|open| open == place),
        place,
    })
}

/// The card that floats.
pub(super) fn floating(
    model: &AppModel,
    open: &MusicCard,
    states: &dyn ServerStates,
) -> Option<FloatingMusicView> {
    Some(FloatingMusicView {
        placement: place(open.anchor),
        card: closable(model, states, open.place)?,
    })
}

/// The card with its cross, where it is by itself.
pub(super) fn closable(
    model: &AppModel,
    states: &dyn ServerStates,
    place: (ServerId, ChannelId),
) -> Option<MusicCardView> {
    let close = Some(Intent::MusicCard(MusicCardIntent::Close));
    card(model, states, place).map(|card| MusicCardView { close, ..card })
}

/// What the card shows of the music of this channel, if it plays any.
pub(super) fn card(
    model: &AppModel,
    states: &dyn ServerStates,
    place: (ServerId, ChannelId),
) -> Option<MusicCardView> {
    let (server, channel) = place;
    let state = states.state(server)?;
    let media = PlaybackMedia::Music;
    let playing = state.playing(channel, media)?;
    let lang = model.lang();
    let entry = &playing.entry;
    let mine = ChannelFacts::of(state, channel).controls(entry);
    let left = wait_left(playing, model.storage.clock.now());
    let movable = mine && !playing.is_stuck();
    let (time, progress) = banner::progress(model, states, (place, playing), movable);
    let volume = (states.active_voice() == Some(place)).then(|| {
        let label = PlaybackLabel::MyVolume.text(lang);
        panels::slider(model, Slider::PlaybackVolume, label)
    });
    Some(MusicCardView {
        playing: banner::item((media, entry), lang),
        requester: banner::requester(entry, lang),
        // Whoever has the button reads the wait on it.
        state: said(playing, left.filter(|_| !mine), lang),
        time,
        progress,
        volume,
        controls: mine.then(|| controls(playing, place, left, lang)),
        queue: queue::button(model, state, (place, media)),
        close: None,
    })
}

/// What holds the music back, or its state. `left`: the wait to say with it.
fn said(playing: &PlayingNow, left: Option<Duration>, lang: Lang) -> Option<String> {
    let label = match (playing.hold, left) {
        (Some(PlaybackHold::Refused { .. }), Some(left)) => {
            return Some(PlaybackText::HeldRefusedFor(clock(left)).text(lang));
        }
        (Some(PlaybackHold::Refused { .. }), None) => PlaybackLabel::HeldRefused,
        (Some(PlaybackHold::Lost), _) => PlaybackLabel::HeldLost,
        (Some(PlaybackHold::Ready), _) => PlaybackLabel::HeldReady,
        (None | Some(PlaybackHold::Unknown), _) => banner::state_label(playing.clock.clock.state)?,
    };
    Some(label.text(lang).to_owned())
}

fn controls(
    playing: &PlayingNow,
    (server, channel): (ServerId, ChannelId),
    left: Option<Duration>,
    lang: Lang,
) -> MusicControlsView {
    let entry = playing.entry.entry_id;
    let order = |order| Intent::PlaybackOrder(server, channel, order);
    let paused = playing.hold.is_some() || playing.clock.clock.state == PlaybackState::Paused;
    let (short, hint, toggle) = if paused {
        let resume = PlaybackOrder::Resume(entry);
        (PlaybackLabel::ResumeShort, PlaybackLabel::Resume, resume)
    } else {
        let pause = PlaybackOrder::Pause(entry);
        (PlaybackLabel::PauseShort, PlaybackLabel::Pause, pause)
    };
    MusicControlsView {
        toggle: MusicToggleView {
            paused,
            label: match left {
                Some(left) => PlaybackText::ResumeIn(clock(left)).text(lang),
                None => short.text(lang).to_owned(),
            },
            hint: hint.text(lang).to_owned(),
            intent: (!playing.is_stuck()).then(|| order(toggle)),
        },
        next: (
            PlaybackLabel::Next.text(lang).to_owned(),
            order(PlaybackOrder::Skip(playing.media, entry)),
        ),
    }
}
