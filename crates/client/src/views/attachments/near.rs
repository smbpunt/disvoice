//! Pictures near the visible zone (F240): those of the rows the thread
//! list rendered in its last draw, the visible ones plus rows of its
//! overdraw when it lays them out to measure them (at rest, the visible
//! ones only). After each draw of the root, the model hears of them if
//! they changed; it fetches the thumbnails it does not have. And the GIF under the pointer (F241),
//! told to the model only once the pointer stayed on it a moment: a
//! pointer passing over the thread fetches nothing.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use disvoice_client_core::app::{FileId, FilesIntent, Intent, PictureIntent};
use gpui::{App, Window};

use crate::intents::Intents;

#[derive(Default)]
struct Seen {
    /// Drawn by the current draw.
    drawn: Vec<FileId>,
    /// Last told to the model.
    told: Vec<FileId>,
    /// GIF under the pointer, not yet told.
    pointed: Option<FileId>,
}

/// How long the pointer stays on a GIF before it plays.
const HOVER_DELAY: Duration = Duration::from_millis(180);

/// Pictures drawn by the thread, shared by the root and the list.
#[derive(Clone, Default)]
pub(crate) struct NearPictures(Rc<RefCell<Seen>>);

impl NearPictures {
    /// The list drew this picture.
    pub(crate) fn saw(&self, file: FileId) {
        self.0.borrow_mut().drawn.push(file);
    }

    /// Start of a draw of the root: once it is painted, the pictures it
    /// drew are told to the model if they changed.
    pub(crate) fn after_draw(&self, window: &mut Window, intents: &Intents) {
        self.0.borrow_mut().drawn.clear();
        let (seen, intents) = (self.clone(), intents.clone());
        window.on_next_frame(move |_, _| seen.tell(&intents));
    }

    #[cfg(feature = "measure")]
    /// Pictures drawn by the last draw, for the measures.
    pub(crate) fn drawn(&self) -> Vec<FileId> {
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
            let drawn = state.told.binary_search(&file).is_ok();
            drop(state);
            if still.is_some() && drawn {
                send(&intents, PictureIntent::Hover(file));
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
    }
}

fn send(intents: &Intents, intent: PictureIntent) {
    intents.send(Intent::Files(FilesIntent::Pictures(intent)));
}
