//! The image viewer (F242), as pure state: the images of one message, in
//! their order, the one shown, and its whole bytes, held only while it is
//! open. Opened on the image of a direct link (F386), it holds that one
//! picture alone.

use std::sync::Arc;

use disvoice_protocol::MessageId;

use crate::app::intent::ViewerStep;
use crate::files::picture_id::PictureId;

/// Whole bytes of a picture (the viewer's, or the hovered GIF's).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Whole {
    /// On its way.
    Loading,
    /// Received.
    Ready(Arc<[u8]>),
    /// Not received (the banner does not say it: the viewer does).
    Failed,
    /// Larger than what is held in memory to be shown.
    TooLarge,
}

/// The viewer, open on an image of a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Viewer {
    pub(crate) message: MessageId,
    /// Images of the message, in their order; `shown` is always one of
    /// them.
    files: Vec<PictureId>,
    shown: PictureId,
    pub(crate) whole: Whole,
}

/// What a change of the message does to the viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Followed {
    /// The image shown is still there.
    Kept,
    /// The image shown left the message (removed by an edit, a cleanup,
    /// or with its message): the viewer closes.
    Gone,
}

impl Viewer {
    /// Opens on `file`, one of `files`; `None` if it is not among them.
    pub(crate) fn open(message: MessageId, files: Vec<PictureId>, file: PictureId) -> Option<Self> {
        files.contains(&file).then_some(Self {
            message,
            files,
            shown: file,
            whole: Whole::Loading,
        })
    }

    /// The image shown.
    pub(crate) fn current(&self) -> &PictureId {
        &self.shown
    }

    /// Position of the image shown and number of images.
    pub(crate) fn position(&self) -> (usize, usize) {
        let index = self.files.iter().position(|id| *id == self.shown);
        (index.unwrap_or(0), self.files.len())
    }

    /// The image on this side, if any.
    fn beside(&self, step: ViewerStep) -> Option<PictureId> {
        let (index, _) = self.position();
        let index = match step {
            ViewerStep::Previous => index.checked_sub(1)?,
            ViewerStep::Next => index + 1,
        };
        self.files.get(index).cloned()
    }

    /// Is there an image on this side?
    pub(crate) fn can(&self, step: ViewerStep) -> bool {
        self.beside(step).is_some()
    }

    /// Moves to the image on this side: `false` at the end (no wrap).
    pub(crate) fn step(&mut self, step: ViewerStep) -> bool {
        let Some(file) = self.beside(step) else {
            return false;
        };
        self.shown = file;
        self.whole = Whole::Loading;
        true
    }

    /// The images of the message are now `files`.
    pub(crate) fn follow(&mut self, files: Vec<PictureId>) -> Followed {
        if files.contains(&self.shown) {
            self.files = files;
            Followed::Kept
        } else {
            Followed::Gone
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use disvoice_protocol::FileId;

    fn file(id: u64) -> PictureId {
        PictureId::File(FileId::new(id).unwrap_or_else(|error| panic!("{error}")))
    }

    fn viewer(on: u64) -> Viewer {
        let message = MessageId::new(1).unwrap_or_else(|error| panic!("{error}"));
        Viewer::open(message, vec![file(1), file(2), file(3)], file(on))
            .unwrap_or_else(|| panic!("opened"))
    }

    /// The arrows go through the images of the message in their order,
    /// and stop at each end.
    #[test]
    fn the_arrows_follow_the_order_of_the_message() {
        let mut viewer = viewer(2);
        assert_eq!(viewer.position(), (1, 3));
        assert!(viewer.step(ViewerStep::Next));
        assert_eq!(*viewer.current(), file(3));
        assert!(!viewer.step(ViewerStep::Next));
        assert!(viewer.step(ViewerStep::Previous));
        assert!(viewer.step(ViewerStep::Previous));
        assert_eq!(*viewer.current(), file(1));
        assert!(!viewer.can(ViewerStep::Previous));
    }

    #[test]
    fn a_file_outside_the_message_does_not_open() {
        let message = MessageId::new(1).unwrap_or_else(|error| panic!("{error}"));
        assert!(Viewer::open(message, vec![file(1)], file(9)).is_none());
    }

    /// Another image removed: the one shown stays, at its new place. The
    /// one shown removed: the viewer closes.
    #[test]
    fn a_removed_image_moves_or_closes_the_viewer() {
        let mut viewer = viewer(3);
        assert_eq!(viewer.follow(vec![file(1), file(3)]), Followed::Kept);
        assert_eq!(viewer.position(), (1, 2));
        assert_eq!(viewer.follow(vec![file(1)]), Followed::Gone);
    }
}
