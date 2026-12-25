//! System sharing under the `client-core` contracts ([`SourcePicker`],
//! [`VideoCodecs`]): what the client gives the application at launch.
//!
//! What the launcher finds here (F448, F451, F452):
//!
//! - macOS: `sources()` is `None`. `pick(System(Some(Screen)))` or
//!   `pick(System(Some(Window)))` shows the system's picker on one kind,
//!   without the windows of Disvoice; it answers with a source or
//!   `Cancelled`, and can be shown again while a share runs.
//! - Windows: `sources()` lists screens and windows, with keys that do not
//!   change from one list to the next; `picture(key)` draws one, without
//!   ever waiting long for a frozen window; `pick(Listed(key))` opens one.
//! - Elsewhere: unavailable.
//!
//! On both, a source captures nothing before its `start`, closes no other
//! when it opens (F456), and says when it goes away (`FrameSink::end`).
//! Nothing listed or chosen is kept here (F451).

use std::sync::Arc;

use disvoice_client_core::media::{
    DisplayBuffer, FrameSize, MediaError, PickDone, PickRequest, ShareSupport, SourceKey,
    SourceOption, SourcePicker, SourcePicture, VideoCodecs, VideoDecoder, VideoEncoder,
};

use super::PickedShare;
use super::ShareError;

/// System screen sharing.
#[derive(Default)]
pub struct SystemShare {
    /// Windows being drawn, among them those that no longer answer.
    #[cfg(windows)]
    drawings: super::imp::Patient,
    /// Pictures are left in memory.
    plain_pictures: bool,
}

impl SystemShare {
    /// System sharing, nothing being drawn.
    pub fn new() -> Self {
        Self::default()
    }

    /// With `plain`, leaves the decoded pictures in memory, even where the
    /// system has buffers to draw them directly.
    #[must_use]
    pub fn with_plain_pictures(mut self, plain: bool) -> Self {
        self.plain_pictures = plain;
        self
    }
}

/// Opens a source of the list drawn by the client: only on Windows.
#[cfg(windows)]
fn open_listed(source: SourceKey) -> Result<PickedShare, ShareError> {
    super::imp::open(source)
}

#[cfg(not(windows))]
fn open_listed(_source: SourceKey) -> Result<PickedShare, ShareError> {
    Err(ShareError::Gone)
}

impl SourcePicker for SystemShare {
    fn support(&self) -> ShareSupport {
        super::support()
    }

    #[cfg(windows)]
    fn sources(&self) -> Option<Vec<SourceOption>> {
        Some(super::imp::sources())
    }

    #[cfg(not(windows))]
    fn sources(&self) -> Option<Vec<SourceOption>> {
        None
    }

    #[cfg(windows)]
    fn picture(&self, source: SourceKey) -> SourcePicture {
        super::imp::picture(&self.drawings, source)
    }

    #[cfg(not(windows))]
    fn picture(&self, _source: SourceKey) -> SourcePicture {
        SourcePicture::Missing
    }

    fn pick(&self, request: PickRequest, done: PickDone) {
        let done = move |result: Result<PickedShare, ShareError>| done(result.map_err(Into::into));
        match request {
            PickRequest::Listed(source) => done(open_listed(source)),
            PickRequest::System(kind) => super::pick(kind, Box::new(done)),
        }
    }
}

impl VideoCodecs for SystemShare {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        super::video_encoder().map_err(Into::into)
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        super::video_decoder().map_err(Into::into)
    }

    fn display_buffer(
        &self,
        size: FrameSize,
    ) -> Result<Option<Arc<dyn DisplayBuffer>>, MediaError> {
        if self.plain_pictures {
            return Ok(None);
        }
        super::display_buffer(size)
    }
}

#[cfg(test)]
mod tests {
    use disvoice_client_core::media::PickError;

    use super::*;

    /// Outside Windows, the client has no list to draw; a choice
    /// always returns an answer, once.
    #[test]
    #[cfg(not(windows))]
    fn the_system_picker_is_used_outside_windows() {
        use std::sync::mpsc;
        use std::time::Duration;

        let system = SystemShare::new();
        assert_eq!(system.sources(), None);
        assert_eq!(system.picture(SourceKey(1)), SourcePicture::Missing);
        let (sent, received) = mpsc::channel();
        let listed = PickRequest::Listed(SourceKey(1));
        system.pick(
            listed,
            Box::new(move |result| drop(sent.send(result.err()))),
        );
        assert!(matches!(received.recv().unwrap(), Some(PickError::Gone)));
        if system.support() != ShareSupport::Available {
            let (sent, received) = mpsc::channel();
            system.pick(
                PickRequest::System(None),
                Box::new(move |result| drop(sent.send(result.err()))),
            );
            let error = received.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(matches!(error, Some(PickError::Unavailable(_))));
        }
    }

    /// Only macOS has buffers that the client draws directly, unless it asks
    /// for plain pictures.
    #[test]
    fn display_buffers_are_those_of_the_system() {
        let size = FrameSize::new(64, 36).unwrap();
        let buffer = SystemShare::new().display_buffer(size).unwrap();
        assert_eq!(buffer.is_some(), cfg!(target_os = "macos"));
        #[cfg(target_os = "macos")]
        {
            let buffer = buffer.unwrap();
            assert_eq!(buffer.size(), size);
            let drawn = super::super::video_surface(buffer.as_ref()).unwrap();
            assert_eq!(drawn.get_width(), 64);
        }
        let plain = SystemShare::new().with_plain_pictures(true);
        assert!(plain.display_buffer(size).unwrap().is_none());
    }

    #[test]
    fn errors_keep_their_meaning() {
        let cancelled: PickError = ShareError::Cancelled.into();
        assert_eq!(cancelled, PickError::Cancelled);
        let failed: PickError = ShareError::System("refusé".into()).into();
        assert_eq!(failed, PickError::Failed("refusé".into()));
    }
}
