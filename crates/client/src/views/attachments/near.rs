//! Pictures near the visible zone (F240): those of the rows the thread
//! list rendered in its last draw, the visible ones plus rows of its
//! overdraw when it lays them out to measure them (at rest, the visible
//! ones only). After each draw of the root, the model hears of them if
//! they changed; it fetches the thumbnails it does not have, and the
//! pictures of the authors of those rows first (F300). And the GIF under
//! the pointer (F241),
//! told to the model only once the pointer stayed on it a moment: a
//! pointer passing over the thread fetches nothing. The GIFs of the
//! library play the same way (F250).

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use disvoice_client_core::app::{
    ChannelId, FileId, FilesIntent, GifId, GifIntent, Intent, MessageId, PictureId, PictureIntent,
};
use gpui::{App, Window};

use crate::intents::Intents;

#[derive(Default)]
struct Seen {
    /// Drawn by the current draw: attached images and pictures of link
    /// previews (F386).
    drawn: Vec<PictureId>,
    /// Last told to the model.
    told: Vec<PictureId>,
    /// GIF under the pointer, not yet told.
    pointed: Option<FileId>,
    /// GIF of the library under the pointer, not yet told (F250).
    pointed_gif: Option<GifId>,
    /// GIFs of the library drawn by the current draw (picker or admin
    /// list), and the last told.
    drawn_gifs: Vec<GifId>,
    told_gifs: Vec<GifId>,
    /// Rows of the thread drawn by the current draw, and the last told:
    /// the pictures of their authors come first (F300).
    drawn_rows: Vec<MessageId>,
    told_rows: Vec<MessageId>,
    /// Channel of the thread drawn.
    channel: Option<ChannelId>,
}

/// How long the pointer stays on a GIF before it plays.
const HOVER_DELAY: Duration = Duration::from_millis(180);

/// Pictures drawn by the thread, shared by the root and the list.
#[derive(Clone, Default)]
pub(crate) struct NearPictures(Rc<RefCell<Seen>>);

impl NearPictures {
    /// The list drew this picture.
    pub(crate) fn saw(&self, picture: PictureId) {
        self.0.borrow_mut().drawn.push(picture);
    }

    /// The thread drew the row of this message (F300).
    pub(crate) fn saw_row(&self, channel: ChannelId, message: MessageId) {
        let mut seen = self.0.borrow_mut();
        seen.channel = Some(channel);
        seen.drawn_rows.push(message);
    }

    /// The GIF list drew this GIF (F250).
    pub(crate) fn saw_gif(&self, gif: &GifId) {
        self.0.borrow_mut().drawn_gifs.push(gif.clone());
    }

    /// Start of a draw of the root: once it is painted, the pictures it
    /// drew are told to the model if they changed.
    pub(crate) fn after_draw(&self, window: &mut Window, intents: &Intents) {
        let mut seen = self.0.borrow_mut();
        seen.drawn.clear();
        seen.drawn_gifs.clear();
        seen.drawn_rows.clear();
        drop(seen);
        let (seen, intents) = (self.clone(), intents.clone());
        window.on_next_frame(move |_, _| seen.tell(&intents));
    }

    /// GIFs drawn by the last draw, for the tests.
    #[cfg(test)]
    pub(crate) fn drawn_gifs(&self) -> Vec<GifId> {
        self.0.borrow().drawn_gifs.clone()
    }

    #[cfg(feature = "measure")]
    /// Pictures drawn by the last draw, for the measures.
    pub(crate) fn drawn(&self) -> Vec<PictureId> {
        self.0.borrow().drawn.clone()
    }

    /// The pointer entered or left the GIF `file`: it plays once the
    /// pointer stayed on it [`HOVER_DELAY`]; it stops when it leaves.
    pub(crate) fn hover(&self, file: FileId, hovered: bool, intents: &Intents, cx: &mut App) {
        if !hovered {
            let mut seen = self.0.borrow_mut();
            if seen.pointed == Some(file) {
                seen.pointed = None;
            }
            drop(seen);
            send(intents, PictureIntent::Unhover(file));
            return;
        }
        self.0.borrow_mut().pointed = Some(file);
        let (seen, intents) = (self.clone(), intents.clone());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let mut state = seen.0.borrow_mut();
            let still = state.pointed.take_if(|pointed| *pointed == file);
            // Gone meanwhile (scrolled away, removed): the thread no
            // longer draws it, nothing plays.
            let drawn = state.told.binary_search(&PictureId::File(file)).is_ok();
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
            self.0
                .borrow_mut()
                .pointed_gif
                .take_if(|pointed| *pointed == gif);
            intents.send(Intent::Gifs(GifIntent::Unhover(gif)));
            return;
        }
        self.0.borrow_mut().pointed_gif = Some(gif.clone());
        let (seen, intents) = (self.clone(), intents.clone());
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            let still = seen
                .0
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

    fn tell(&self, intents: &Intents) {
        let mut seen = self.0.borrow_mut();
        // Kept until the next draw: two callbacks of one frame agree.
        let mut drawn = seen.drawn.clone();
        drawn.sort_unstable();
        drawn.dedup();
        if drawn != seen.told {
            seen.told = drawn.clone();
            send(intents, PictureIntent::Near(drawn));
        }
        let mut gifs = seen.drawn_gifs.clone();
        gifs.sort_unstable_by(|a, b| a.as_str().cmp(b.as_str()));
        gifs.dedup();
        if gifs != seen.told_gifs {
            seen.told_gifs = gifs.clone();
            intents.send(Intent::Gifs(GifIntent::Near(gifs)));
        }
        let mut rows = seen.drawn_rows.clone();
        rows.sort_unstable();
        rows.dedup();
        if rows != seen.told_rows
            && let Some(channel) = seen.channel
        {
            seen.told_rows = rows.clone();
            send(intents, PictureIntent::Rows { channel, rows });
        }
    }
}

fn send(intents: &Intents, intent: PictureIntent) {
    intents.send(Intent::Files(FilesIntent::Pictures(intent)));
}
