//! The queues of a voice channel (F528), that of its music and that of its
//! videos: one at a time in the right column, each with its own numbers.

use std::time::Duration;

use disvoice_protocol::{PlaybackEntry, PlaybackMedia};

use super::super::intent::{Intent, PlaybackOrder};
use super::super::model::AppModel;
use super::super::model::playback::{QueueOf, sees_queue};
use super::super::playback::ChannelFacts;
use super::super::states::ServerStates;
use super::banner::{PlaybackBannerView, PlayingView, banner, item};
use super::music_card::{self, MusicCardView};
use super::playback::clock;
use crate::i18n::{Lang, PlaybackLabel, PlaybackText};
use crate::state::ServerState;

/// Button of a queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueButtonView {
    /// "File de la musique" or "File des vidéos".
    pub label: String,
    /// Items that wait; nothing at zero.
    pub count: Option<String>,
    /// The queue is open.
    pub open: bool,
    /// Opens or closes it.
    pub intent: Intent,
}

/// The queue of the music, or of the videos, of a voice channel, in the right
/// column (F528).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueView {
    /// "File de la musique" or "File des vidéos".
    pub title: String,
    /// Name of the voice channel.
    pub channel: String,
    /// Closes the queue.
    pub close: Intent,
    /// The video that plays, unless the call view already has its bar.
    pub banner: Option<Box<PlaybackBannerView>>,
    /// The music that plays, as on its card (F527).
    pub music: Option<Box<MusicCardView>>,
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

/// Opens or closes this queue; absent for whoever does not see it.
pub(super) fn button(
    model: &AppModel,
    state: &ServerState,
    of: QueueOf,
) -> Option<QueueButtonView> {
    let ((server, channel), media) = of;
    if !sees_queue(state, channel) {
        return None;
    }
    let open = model.side.shown.queue() == Some(of);
    let order = if open {
        PlaybackOrder::CloseQueue
    } else {
        PlaybackOrder::OpenQueue(media)
    };
    let waiting = state.playback_queue(channel, media).map_or(0, <[_]>::len);
    Some(QueueButtonView {
        label: PlaybackLabel::Queue(media).text(model.lang()).to_owned(),
        count: (waiting > 0).then(|| waiting.to_string()),
        open,
        intent: Intent::PlaybackOrder(server, channel, order),
    })
}

/// The queue open in the right column of this server.
pub(super) fn view(model: &AppModel, states: &dyn ServerStates, of: QueueOf) -> Option<QueueView> {
    let (place, media) = of;
    let (server, channel) = place;
    let state = states.state(server)?;
    let info = state.channel(channel)?;
    let lang = model.lang();
    let facts = ChannelFacts::of(state, channel);
    let known = state.playback_queue(channel, media).is_some();
    let waiting = facts.queue(media);
    let items = waiting.iter().zip(1..).map(|(entry, number)| {
        let remove = PlaybackOrder::Remove(media, entry.entry_id);
        let remove = Intent::PlaybackOrder(server, channel, remove);
        QueueItemView {
            number,
            playing: item((media, entry), lang),
            details: details(entry, lang),
            remove: facts
                .controls(entry)
                .then(|| (PlaybackLabel::Remove.text(lang).to_owned(), remove)),
        }
    });
    let (banner, music) = top(model, states, of);
    Some(QueueView {
        title: PlaybackLabel::Queue(media).text(lang).to_owned(),
        channel: info.name.to_string(),
        close: Intent::PlaybackOrder(server, channel, PlaybackOrder::CloseQueue),
        banner,
        music,
        note: match (known, waiting.is_empty()) {
            (false, _) => Some(PlaybackLabel::Loading.text(lang).to_owned()),
            (true, true) => Some(PlaybackLabel::QueueEmpty.text(lang).to_owned()),
            (true, false) => None,
        },
        items: items.collect(),
    })
}

/// What plays, over what waits: the banner of the video, or the card of the
/// music. Neither has a button to the queue it is already in.
fn top(
    model: &AppModel,
    states: &dyn ServerStates,
    (place, media): QueueOf,
) -> (Option<Box<PlaybackBannerView>>, Option<Box<MusicCardView>>) {
    match media {
        // Already in the call view, it would be there twice.
        PlaybackMedia::Video if model.video_in_call(states) == Some(place) => (None, None),
        PlaybackMedia::Video => {
            let banner = banner(model, states, place).map(|banner| PlaybackBannerView {
                queue: None,
                ..banner
            });
            (banner.map(Box::new), None)
        }
        PlaybackMedia::Music => {
            let card = music_card::card(model, states, place).map(|card| MusicCardView {
                queue: None,
                ..card
            });
            (None, card.map(Box::new))
        }
    }
}

/// "Demandé par Alice · 3:32".
fn details(entry: &PlaybackEntry, lang: Lang) -> String {
    let by = PlaybackText::RequestedBy(entry.requester.nickname.to_string()).text(lang);
    match entry.duration_ms {
        Some(length) => format!("{by} · {}", clock(Duration::from_millis(length.get()))),
        None => by,
    }
}
