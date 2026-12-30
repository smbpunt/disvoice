//! The queues of a voice channel (F528), that of its music and that of its
//! videos: one at a time in the right column, each with its own numbers.

use std::sync::Arc;
use std::time::Duration;

#[cfg(feature = "test-support")]
use disvoice_protocol::ChannelId;
use disvoice_protocol::{PlaybackEntry, PlaybackEntryId, PlaybackMedia, Role};

use super::super::arming::ArmTarget;
use super::super::intent::{Intent, PlaybackOrder, QueueOrder};
use super::super::model::AppModel;
use super::super::model::playback::{QueueOf, sees_queue};
use super::super::playback::{ChannelFacts, DropSide, drop_side};
use super::super::states::ServerStates;
use super::ConfirmView;
use super::banner::{PlaybackBannerView, PlayingView, banner, item};
use super::music_card::{self, MusicCardView};
use super::playback::clock;
use crate::desktop::MotionPreference;
use crate::i18n::{GestureLabel, Lang, PlaybackLabel, PlaybackText};
#[cfg(feature = "test-support")]
use crate::servers::ServerId;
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
    /// Which one it is.
    pub id: QueueId,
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
    /// Its buttons (F562).
    pub buttons: QueueButtonsView,
    /// What waits, in order. Shared with the list, which draws only the rows on
    /// screen.
    pub items: Arc<[QueueItemView]>,
    /// The order changes by dragging a row (admins, F562).
    pub movable: bool,
    /// Said in place of the items: nothing waits, or the queue is awaited.
    pub note: Option<String>,
    /// Animations that the system asks for: a long title slides, or has a
    /// tooltip (F567).
    pub motion: MotionPreference,
}

/// The music, or the videos, of a voice channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QueueId(QueueOf);

impl QueueId {
    /// The music of a channel of no server, for the interface's own tests,
    /// which cannot name a server.
    #[cfg(feature = "test-support")]
    pub fn for_interface_tests(channel: ChannelId) -> Self {
        Self(((ServerId(0), channel), PlaybackMedia::Music))
    }

    /// What a row dropped on another sends.
    pub fn dropped(self, entry: PlaybackEntryId, onto: PlaybackEntryId) -> Intent {
        self.order(QueueOrder::Move { entry, onto })
    }

    fn order(self, order: QueueOrder) -> Intent {
        let ((server, channel), media) = self.0;
        Intent::PlaybackOrder(server, channel, PlaybackOrder::Whole(media, order))
    }
}

/// Buttons of a queue, which act on it alone (F562): the text and the action.
/// Absent for whoever may not, or when they would do nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueButtonsView {
    /// "Suivant", unless what plays is shown over the queue with its own.
    pub next: Option<(String, Intent)>,
    /// "Vider la file", pressed twice (admins).
    pub clear: Option<ConfirmView>,
    /// "Retirer mes demandes", in one press (members).
    pub clear_mine: Option<(String, Intent)>,
    /// "Tout arrêter", pressed twice.
    pub stop: Option<ConfirmView>,
}

impl QueueButtonsView {
    /// Is there none?
    pub fn is_empty(&self) -> bool {
        self.next.is_none()
            && self.clear.is_none()
            && self.clear_mine.is_none()
            && self.stop.is_none()
    }
}

/// Where a dragged row goes, dropped on another of `items`; `None`: nowhere.
pub fn queue_drop_side(
    items: &[QueueItemView],
    entry: PlaybackEntryId,
    onto: PlaybackEntryId,
) -> Option<DropSide> {
    drop_side(items.iter().map(|item| item.entry), entry, onto)
}

/// An item that waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueueItemView {
    /// Itself: its number changes with the queue.
    pub entry: PlaybackEntryId,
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
            entry: entry.entry_id,
            number,
            playing: item((media, entry), lang),
            details: details(entry, lang),
            remove: facts
                .controls(entry)
                .then(|| (PlaybackLabel::Remove.text(lang).to_owned(), remove)),
        }
    });
    let (banner, music) = top(model, states, of);
    let id = QueueId(of);
    let topped = banner.is_some() || music.is_some();
    Some(QueueView {
        id,
        buttons: buttons(model, id, state.role(), (&facts, topped)),
        movable: facts.admin().is_ok(),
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
        motion: model.desktop.motion,
    })
}

/// `topped`: what plays is over the queue, with its own "Suivant".
fn buttons(
    model: &AppModel,
    id: QueueId,
    role: Role,
    (facts, topped): (&ChannelFacts<'_>, bool),
) -> QueueButtonsView {
    let lang = model.lang();
    let QueueId(((server, channel), media)) = id;
    let button = |label: PlaybackLabel, intent| (label.text(lang).to_owned(), intent);
    let playing = facts.controlled(media).ok().filter(|_| !topped);
    let clears = facts.may_clear(media).is_ok();
    let twice = |target, (label, question, hint): (PlaybackLabel, GestureLabel, PlaybackLabel)| {
        model.confirm_view(
            target,
            (label.text(lang), question.text(lang), hint.text(lang)),
        )
    };
    QueueButtonsView {
        next: playing.map(|playing| {
            let skip = PlaybackOrder::Skip(media, playing.entry.entry_id);
            let skip = Intent::PlaybackOrder(server, channel, skip);
            button(PlaybackLabel::Next, skip)
        }),
        clear: (clears && role == Role::Admin).then(|| {
            let texts = (
                PlaybackLabel::ClearQueue,
                GestureLabel::ClearQuestion,
                PlaybackLabel::ClearHint,
            );
            twice(ArmTarget::Queue(server, channel, media), texts)
        }),
        clear_mine: (clears && role == Role::Member)
            .then(|| button(PlaybackLabel::ClearMine, id.order(QueueOrder::ClearMine))),
        stop: facts.may_stop(media).is_ok().then(|| {
            let texts = (
                PlaybackLabel::StopAll,
                GestureLabel::StopQuestion,
                PlaybackLabel::StopHint,
            );
            twice(ArmTarget::Playback(server, channel, media), texts)
        }),
    }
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
