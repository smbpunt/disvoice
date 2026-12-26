//! Fake source pickers, one per system, for the tests of the launcher:
//! [`FakeWindowsPicker`] lists sources and draws them, [`FakeMacPicker`]
//! shows a system picker that answers when the test says so. Both follow
//! the contract of [`SourcePicker`] and count their captures in
//! [`Captures`]: which ones run, and which never should have.

use std::sync::{Arc, Mutex};

use disvoice_protocol::ShareSource;

use super::MediaError;
use super::backend::{
    PickDone, PickError, PickRequest, PickedShare, ShareSupport, SourceKey, SourceOption,
    SourcePicker, UnavailableReason,
};
use super::fake::{StereoBeep, TestPattern};
use super::frame::FrameSize;
use super::source_picture::{SourceImage, SourcePicture};
use super::traits::{CaptureRequest, FrameSink, ScreenSource, SourceEnd};

/// One source opened by a fake picker, by the label of its pattern.
struct Opened {
    tag: u8,
    /// Entry of the capture, once started.
    sink: Option<FrameSink>,
    dropped: bool,
}

/// Sources opened by a fake picker, followed until they are dropped.
#[derive(Clone, Default)]
pub(crate) struct Captures(Arc<Mutex<Vec<Opened>>>);

impl Captures {
    /// Opens the source `tag`, not started.
    fn open(&self, tag: u8, kind: ShareSource) -> PickedShare {
        let mut opened = self.0.lock().unwrap();
        opened.push(Opened {
            tag,
            sink: None,
            dropped: false,
        });
        let video = FollowedSource {
            pattern: TestPattern::new(FrameSize::new(640, 360).unwrap(), tag),
            kind,
            index: opened.len() - 1,
            captures: self.clone(),
        };
        PickedShare {
            video: Box::new(video),
            audio: Some(Box::new(StereoBeep::default())),
        }
    }

    /// Labels of the sources whose capture has started, stopped since or not.
    pub(crate) fn started(&self) -> Vec<u8> {
        self.tags(|source| source.sink.is_some())
    }

    /// Labels of the sources being captured now.
    pub(crate) fn running(&self) -> Vec<u8> {
        self.tags(|source| source.sink.is_some() && !source.dropped)
    }

    /// Labels of the sources dropped, started or not.
    pub(crate) fn dropped(&self) -> Vec<u8> {
        self.tags(|source| source.dropped)
    }

    /// The source `tag` goes away: window closed, screen unplugged.
    pub(crate) fn end(&self, tag: u8) {
        for source in self.0.lock().unwrap().iter() {
            if let Some(sink) = source.sink.as_ref().filter(|_| source.tag == tag) {
                sink.end(SourceEnd::Closed);
            }
        }
    }

    fn tags(&self, wanted: impl Fn(&Opened) -> bool) -> Vec<u8> {
        let opened = self.0.lock().unwrap();
        let kept = opened.iter().filter(|source| wanted(source));
        kept.map(|source| source.tag).collect()
    }
}

/// Test pattern whose start and end are written down.
struct FollowedSource {
    pattern: TestPattern,
    kind: ShareSource,
    index: usize,
    captures: Captures,
}

impl ScreenSource for FollowedSource {
    fn kind(&self) -> ShareSource {
        self.kind
    }

    fn start(&mut self, request: CaptureRequest, sink: FrameSink) -> Result<(), MediaError> {
        self.captures.0.lock().unwrap()[self.index].sink = Some(sink.clone());
        self.pattern.start(request, sink)
    }

    fn again(&self) -> Box<dyn ScreenSource> {
        self.captures.open(self.pattern.tag(), self.kind).video
    }
}

impl Drop for FollowedSource {
    fn drop(&mut self) {
        self.captures.0.lock().unwrap()[self.index].dropped = true;
    }
}

/// Windows: a list drawn by the client. The label of a source's pattern,
/// and the shade of its thumbnail, are its key.
pub(crate) struct FakeWindowsPicker {
    sources: Mutex<Vec<SourceOption>>,
    /// Windows that no longer answer: only their icon is left.
    frozen: Mutex<Vec<SourceKey>>,
    pub(crate) captures: Captures,
}

impl FakeWindowsPicker {
    pub(crate) fn new(sources: Vec<SourceOption>) -> Self {
        Self {
            sources: Mutex::new(sources),
            frozen: Mutex::default(),
            captures: Captures::default(),
        }
    }

    /// What the next lists contain.
    pub(crate) fn set_sources(&self, sources: Vec<SourceOption>) {
        *self.sources.lock().unwrap() = sources;
    }

    /// This window no longer answers.
    pub(crate) fn freeze(&self, source: SourceKey) {
        self.frozen.lock().unwrap().push(source);
    }

    fn find(&self, key: SourceKey) -> Option<SourceOption> {
        let sources = self.sources.lock().unwrap();
        sources.iter().find(|source| source.key == key).cloned()
    }
}

impl SourcePicker for FakeWindowsPicker {
    fn support(&self) -> ShareSupport {
        ShareSupport::Available
    }

    fn sources(&self) -> Option<Vec<SourceOption>> {
        Some(self.sources.lock().unwrap().clone())
    }

    fn picture(&self, source: SourceKey) -> SourcePicture {
        if self.find(source).is_none() {
            return SourcePicture::Missing;
        }
        let image = SourceImage::new(1, 1, vec![source.0 as u8; 4]).unwrap();
        if self.frozen.lock().unwrap().contains(&source) {
            SourcePicture::Icon(image)
        } else {
            SourcePicture::Thumbnail(image)
        }
    }

    fn pick(&self, request: PickRequest, done: PickDone) {
        let listed = match request {
            PickRequest::Listed(key) => self.find(key),
            PickRequest::System(_) => None,
        };
        done(match listed {
            Some(source) => Ok(self.captures.open(source.key.0 as u8, source.kind)),
            None => Err(match request {
                PickRequest::Listed(_) => PickError::Gone,
                PickRequest::System(_) => PickError::Unavailable(UnavailableReason::NotSupported),
            }),
        });
    }
}

/// macOS: the picker of the system, which waits for the test to answer.
#[derive(Default)]
pub(crate) struct FakeMacPicker {
    /// What each opening was asked to show, in order.
    openings: Mutex<Vec<Option<ShareSource>>>,
    waiting: Mutex<Option<PickDone>>,
    pub(crate) captures: Captures,
}

impl FakeMacPicker {
    /// What each opening was asked to show, in order.
    pub(crate) fn openings(&self) -> Vec<Option<ShareSource>> {
        self.openings.lock().unwrap().clone()
    }

    /// The user chooses the source `tag` in the open picker.
    pub(crate) fn choose(&self, tag: u8, kind: ShareSource) {
        let picked = self.captures.open(tag, kind);
        self.answer(Ok(picked));
    }

    /// The user closes the open picker, or the system fails.
    pub(crate) fn refuse(&self, error: PickError) {
        self.answer(Err(error));
    }

    fn answer(&self, result: Result<PickedShare, PickError>) {
        let done = self.waiting.lock().unwrap().take();
        done.expect("no system picker open")(result);
    }
}

impl SourcePicker for FakeMacPicker {
    fn support(&self) -> ShareSupport {
        ShareSupport::Available
    }

    fn sources(&self) -> Option<Vec<SourceOption>> {
        None
    }

    fn picture(&self, _source: SourceKey) -> SourcePicture {
        SourcePicture::Missing
    }

    fn pick(&self, request: PickRequest, done: PickDone) {
        let PickRequest::System(kind) = request else {
            return done(Err(PickError::Gone));
        };
        self.openings.lock().unwrap().push(kind);
        let replaced = self.waiting.lock().unwrap().replace(done);
        if let Some(replaced) = replaced {
            replaced(Err(PickError::Cancelled));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::super::backend::SourceTitle;
    use super::super::sender::Feed;
    use super::super::traits::frame_feed;
    use super::*;

    fn window(key: u64) -> SourceOption {
        SourceOption {
            key: SourceKey(key),
            kind: ShareSource::Window,
            title: SourceTitle::Window(format!("window {key}")),
            process: None,
        }
    }

    fn pick(
        picker: &dyn SourcePicker,
        request: PickRequest,
    ) -> Receiver<Result<PickedShare, PickError>> {
        let (sent, received) = channel();
        picker.pick(request, Box::new(move |result| drop(sent.send(result))));
        received
    }

    fn start(share: &mut PickedShare) -> Arc<Feed> {
        let (sink, feed) = frame_feed();
        let request = CaptureRequest {
            max_size: FrameSize::FULL_HD,
            frame_rate: 30,
        };
        share.video.start(request, sink).unwrap();
        feed
    }

    /// F456: the second source opens and runs beside the first; dropping
    /// one leaves the other. F452: the one that goes away says so.
    #[test]
    fn two_listed_sources_run_side_by_side() {
        let picker = FakeWindowsPicker::new(vec![window(1), window(2)]);
        let open = |key| {
            let request = PickRequest::Listed(SourceKey(key));
            pick(&picker, request).recv().unwrap()
        };
        let mut first = open(1).unwrap();
        assert!(picker.captures.started().is_empty(), "opened, not captured");
        let first_feed = start(&mut first);
        let mut second = open(2).unwrap();
        let second_feed = start(&mut second);
        assert_eq!(picker.captures.running(), [1, 2]);
        picker.captures.end(2);
        assert!(second_feed.ended().borrow().is_some() && first_feed.ended().borrow().is_none());
        drop(second);
        assert_eq!(picker.captures.running(), [1]);
        assert_eq!(picker.captures.dropped(), [2]);
    }

    /// F452: a refresh keeps the keys, a source that left cannot be opened
    /// nor drawn, a frozen window only has its icon.
    #[test]
    fn a_source_that_left_the_list_is_neither_opened_nor_drawn() {
        let picker = FakeWindowsPicker::new(vec![window(1), window(2)]);
        picker.freeze(SourceKey(2));
        assert!(matches!(
            picker.picture(SourceKey(1)),
            SourcePicture::Thumbnail(_)
        ));
        assert!(matches!(
            picker.picture(SourceKey(2)),
            SourcePicture::Icon(_)
        ));
        picker.set_sources(vec![window(2)]);
        assert_eq!(picker.sources(), Some(vec![window(2)]));
        assert_eq!(picker.picture(SourceKey(1)), SourcePicture::Missing);
        let gone = pick(&picker, PickRequest::Listed(SourceKey(1)));
        assert!(matches!(gone.recv().unwrap(), Err(PickError::Gone)));
        let system = pick(&picker, PickRequest::System(Some(ShareSource::Window)));
        assert!(matches!(
            system.recv().unwrap(),
            Err(PickError::Unavailable(_))
        ));
    }

    /// F448: opened on the screens or the windows, cancelled, opened again
    /// while a source runs, replaced while it waits.
    #[test]
    fn the_system_picker_opens_again_while_a_source_runs() {
        let picker = FakeMacPicker::default();
        assert_eq!(picker.sources(), None);
        let screens = pick(&picker, PickRequest::System(Some(ShareSource::Screen)));
        assert!(screens.try_recv().is_err(), "waits for the user");
        picker.choose(1, ShareSource::Screen);
        let mut shared = screens.recv().unwrap().unwrap();
        assert_eq!(shared.video.kind(), ShareSource::Screen);
        let _feed = start(&mut shared);

        let windows = PickRequest::System(Some(ShareSource::Window));
        let cancelled = pick(&picker, windows);
        picker.refuse(PickError::Cancelled);
        assert!(matches!(
            cancelled.recv().unwrap(),
            Err(PickError::Cancelled)
        ));
        let replaced = pick(&picker, windows);
        let last = pick(&picker, windows);
        assert!(matches!(
            replaced.recv().unwrap(),
            Err(PickError::Cancelled)
        ));
        picker.choose(2, ShareSource::Window);
        assert!(last.recv().unwrap().is_ok());
        assert_eq!(
            picker.captures.running(),
            [1],
            "the share was never touched"
        );
        assert_eq!(picker.openings().len(), 4);
    }
}
