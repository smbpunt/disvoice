//! Pictures near the visible zone (F240): those of the rows the thread
//! list rendered in its last draw, the visible ones plus rows of its
//! overdraw when it lays them out to measure them (at rest, the visible
//! ones only). After each draw of a panel, the model hears of what they all
//! show if it changed; it fetches the thumbnails it does not have, and the
//! pictures of the authors of those rows first (F300). And the GIF under
//! the pointer (F241),
//! told to the model only once the pointer stayed on it a moment: a
//! pointer passing over the thread fetches nothing. The GIFs of the
//! library play the same way (F250).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use disvoice_client_core::app::{
    ChannelId, FileId, FilesIntent, GifId, GifIntent, Intent, MessageId, PictureId, PictureIntent,
};
use gpui::{App, EntityId, Window};

use crate::intents::Intents;

/// What the last draw of a panel drew, or what the model was last told.
#[derive(Default)]
struct Drawn {
    /// Attached images and pictures of link previews (F386).
    pictures: Vec<PictureId>,
    /// GIFs of the library (picker or admin list).
    gifs: Vec<GifId>,
    /// Rows of the thread: the pictures of their authors come first (F300).
    rows: Vec<MessageId>,
}

#[derive(Default)]
struct Seen {
    /// By panel: one that GPUI replays draws nothing again, and still shows it.
    drawn: HashMap<EntityId, Drawn>,
    told: Drawn,
    /// GIF under the pointer, not yet told.
    pointed: Option<FileId>,
    /// GIF of the library under the pointer, not yet told (F250).
    pointed_gif: Option<GifId>,
    /// Channel of the thread drawn.
    channel: Option<ChannelId>,
}

impl Seen {
    /// What all the panels show, in order, each once.
    fn shown(&self) -> Drawn {
        let mut shown = Drawn::default();
        for drawn in self.drawn.values() {
            shown.pictures.extend_from_slice(&drawn.pictures);
            shown.gifs.extend_from_slice(&drawn.gifs);
            shown.rows.extend_from_slice(&drawn.rows);
        }
        shown.pictures.sort_unstable();
        shown.pictures.dedup();
        shown
            .gifs
            .sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
        shown.gifs.dedup();
        shown.rows.sort_unstable();
        shown.rows.dedup();
        shown
    }
}

/// How long the pointer stays on a GIF before it plays.
const HOVER_DELAY: Duration = Duration::from_millis(180);

/// Pictures drawn by a panel; what the model hears of is what all those of
/// the window show.
#[derive(Clone)]
pub(crate) struct NearPictures {
    panel: EntityId,
    seen: Rc<RefCell<Seen>>,
}

impl NearPictures {
    /// Those of the first panel of a window.
    pub(crate) fn new(panel: EntityId) -> Self {
        let seen = Rc::default();
        Self { panel, seen }
    }

    /// Those of another panel of the same window.
    pub(crate) fn beside(&self, panel: EntityId) -> Self {
        let seen = Rc::clone(&self.seen);
        Self { panel, seen }
    }

    fn draws(&self, add: impl FnOnce(&mut Drawn)) {
        add(self.seen.borrow_mut().drawn.entry(self.panel).or_default());
    }

    /// The list drew this picture.
    pub(crate) fn saw(&self, picture: PictureId) {
        self.draws(|drawn| drawn.pictures.push(picture));
    }

    /// The thread drew the row of this message (F300).
    pub(crate) fn saw_row(&self, channel: ChannelId, message: MessageId) {
        self.seen.borrow_mut().channel = Some(channel);
        self.draws(|drawn| drawn.rows.push(message));
    }

    /// The GIF list drew this GIF (F250).
    pub(crate) fn saw_gif(&self, gif: &GifId) {
        self.draws(|drawn| drawn.gifs.push(gif.clone()));
    }

    /// Start of a draw of the panel, or the panel left the screen: once the
    /// window is painted, what it shows is told to the model if it changed.
    pub(crate) fn after_draw(&self, window: &mut Window, intents: &Intents) {
        self.seen.borrow_mut().drawn.remove(&self.panel);
        let (seen, intents) = (self.clone(), intents.clone());
        window.on_next_frame(move |_, _| seen.tell(&intents));
    }

    #[cfg(feature = "measure")]
    /// Pictures drawn by the last draw of the panel, for the measures.
    pub(crate) fn drawn(&self) -> Vec<PictureId> {
        let seen = self.seen.borrow();
        let drawn = seen.drawn.get(&self.panel);
        drawn.map_or_else(Vec::new, |drawn| drawn.pictures.clone())
    }

    /// The pointer entered or left the GIF `file`: it plays once the
    /// pointer stayed on it [`HOVER_DELAY`]; it stops when it leaves.
    pub(crate) fn hover(&self, file: FileId, hovered: bool, intents: &Intents, cx: &mut App) {
        if !hovered {
            let mut seen = self.seen.borrow_mut();
            if seen.pointed == Some(file) {
                seen.pointed = None;
            }
            drop(seen);
            send(intents, PictureIntent::Unhover(file));
            return;
        }
        self.seen.borrow_mut().pointed = Some(file);
        let (near, intents) = (self.clone(), intents.clone());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let mut state = near.seen.borrow_mut();
            let still = state.pointed.take_if(|pointed| *pointed == file);
            // Gone meanwhile (scrolled away, removed): the thread no
            // longer draws it, nothing plays.
            let drawn = state
                .told
                .pictures
                .binary_search(&PictureId::File(file))
                .is_ok();
            drop(state);
            if still.is_some() && drawn {
                send(&intents, PictureIntent::Hover(file));
            }
        })
        .detach();
    }

    /// The pointer entered or left a GIF of the library: it plays once
    /// the pointer stayed on it [`HOVER_DELAY`]; it stops when it leaves.
    pub(crate) fn hover_gif(&self, gif: GifId, hovered: bool, intents: &Intents, cx: &mut App) {
        if !hovered {
            self.seen
                .borrow_mut()
                .pointed_gif
                .take_if(|pointed| *pointed == gif);
            intents.send(Intent::Gifs(GifIntent::Unhover(gif)));
            return;
        }
        self.seen.borrow_mut().pointed_gif = Some(gif.clone());
        let (seen, intents) = (self.clone(), intents.clone());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let still = seen
                .seen
                .borrow_mut()
                .pointed_gif
                .take_if(|pointed| *pointed == gif);
            // The model plays it only if its list still shows it.
            if still.is_some() {
                intents.send(Intent::Gifs(GifIntent::Hover(gif)));
            }
        })
        .detach();
    }

    /// After a draw: what it drew is told to the model if it changed.
    pub(crate) fn tell(&self, intents: &Intents) {
        let mut seen = self.seen.borrow_mut();
        // Kept until the next draw: two callbacks of one frame agree.
        let Drawn {
            pictures,
            gifs,
            rows,
        } = seen.shown();
        if pictures != seen.told.pictures {
            seen.told.pictures = pictures.clone();
            send(intents, PictureIntent::Near(pictures));
        }
        if gifs != seen.told.gifs {
            seen.told.gifs = gifs.clone();
            intents.send(Intent::Gifs(GifIntent::Near(gifs)));
        }
        if rows != seen.told.rows
            && let Some(channel) = seen.channel
        {
            seen.told.rows = rows.clone();
            send(intents, PictureIntent::Rows { channel, rows });
        }
    }
}

fn send(intents: &Intents, intent: PictureIntent) {
    intents.send(Intent::Files(FilesIntent::Pictures(intent)));
}
