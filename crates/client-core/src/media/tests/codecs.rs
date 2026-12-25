//! OpenH264 codecs that count the images they are made to encode.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::fake::{OpenH264Decoder, OpenH264Encoder};
use crate::media::{
    EncodedFrame, EncoderTarget, FrameKind, MediaError, VideoCodecs, VideoDecoder, VideoEncoder,
    VideoFrame,
};

/// Test codecs of a share.
#[derive(Default)]
pub(super) struct TestCodecs {
    encoded: Arc<AtomicUsize>,
}

impl TestCodecs {
    /// Images encoded so far, all versions together.
    pub(super) fn encoded(&self) -> usize {
        self.encoded.load(Ordering::Relaxed)
    }
}

impl VideoCodecs for TestCodecs {
    fn encoder(&self) -> Result<Box<dyn VideoEncoder>, MediaError> {
        Ok(Box::new(CountingEncoder {
            inner: OpenH264Encoder::default(),
            encoded: Arc::clone(&self.encoded),
        }))
    }

    fn decoder(&self) -> Result<Box<dyn VideoDecoder>, MediaError> {
        Ok(Box::new(OpenH264Decoder::new()?))
    }
}

struct CountingEncoder {
    inner: OpenH264Encoder,
    encoded: Arc<AtomicUsize>,
}

impl VideoEncoder for CountingEncoder {
    fn encode(
        &mut self,
        frame: &VideoFrame,
        wanted: FrameKind,
    ) -> Result<Option<EncodedFrame>, MediaError> {
        self.encoded.fetch_add(1, Ordering::Relaxed);
        self.inner.encode(frame, wanted)
    }

    fn set_target(&mut self, target: EncoderTarget) -> Result<(), MediaError> {
        self.inner.set_target(target)
    }
}
