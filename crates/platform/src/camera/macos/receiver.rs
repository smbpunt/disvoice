//! Images of a camera, as AVFoundation gives them on its own queue.

use std::ptr::null_mut;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

use disvoice_client_core::media::{CameraSink, VideoFrame};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol};
use objc2::{AllocAnyThread, DefinedClass, define_class, msg_send, sel};
use objc2_av_foundation::{
    AVCaptureConnection, AVCaptureOutput, AVCaptureSession,
    AVCaptureVideoDataOutputSampleBufferDelegate,
};
use objc2_core_foundation::CFString;
use objc2_core_media::{CMClock, CMSampleBuffer, CMTime, CMTimeFlags};
use objc2_core_video::{
    CVImageBuffer, kCVImageBufferYCbCrMatrix_ITU_R_601_4, kCVImageBufferYCbCrMatrixKey,
};

use crate::camera::instant::{Film, captured_at};
use crate::camera::matrix::to_bt709;
use crate::share::macos::{cf, pixels};

/// What the images need, and where they go.
pub(super) struct Ivars {
    /// Holds the clock that dates the images.
    session: Retained<AVCaptureSession>,
    sink: CameraSink,
    /// Never contended: the queue is serial.
    film: Mutex<Film>,
}

define_class!(
    // SAFETY: `NSObject` has no subclassing requirement; the class does not
    // implement `Drop`.
    #[unsafe(super(NSObject))]
    #[name = "DisvoiceCameraReceiver"]
    #[ivars = Ivars]
    pub(super) struct Receiver;

    // SAFETY: `NSObjectProtocol` has no safety requirement.
    unsafe impl NSObjectProtocol for Receiver {}

    // SAFETY: the method below has the signature of the protocol.
    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Receiver {
        // SAFETY: the protocol's signature.
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn output(
            &self,
            _output: &AVCaptureOutput,
            sample: &CMSampleBuffer,
            _connection: &AVCaptureConnection,
        ) {
            self.receive(sample);
        }
    }
);

impl Receiver {
    pub(super) fn new(
        session: Retained<AVCaptureSession>,
        sink: CameraSink,
        frame_rate: u32,
    ) -> Retained<Self> {
        let film = Mutex::new(Film::new(frame_rate));
        let this = Self::alloc().set_ivars(Ivars {
            session,
            sink,
            film,
        });
        // SAFETY: `init` of `NSObject`, on an allocated instance whose ivars
        // are set.
        unsafe { msg_send![super(this), init] }
    }

    /// Hands over an image with the instant of its capture (F486).
    fn receive(&self, sample: &CMSampleBuffer) {
        let ivars = self.ivars();
        // Before the clock: see `captured_at`.
        let now = Instant::now();
        let Some(clock) = clock(&ivars.session) else {
            return;
        };
        let mut film = ivars.film.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((frame, captured)) = read(sample, &mut film, now, clock) {
            ivars.sink.push(frame, captured);
        }
    }
}

/// Copies an image, and says when it was captured; `clock` is the time, read
/// after `now`, of the clock that dated it. `None` for an image to leave out:
/// too close to the previous one, unreadable, or whose instant cannot be told.
fn read(
    sample: &CMSampleBuffer,
    film: &mut Film,
    now: Instant,
    clock: i128,
) -> Option<(VideoFrame, Instant)> {
    // SAFETY: live sample.
    let date = nanos(unsafe { sample.presentation_time_stamp() });
    let Some((date, captured)) = date.and_then(|date| Some((date, captured_at(now, clock, date)?)))
    else {
        tracing::debug!("camera image without a usable date: left out");
        return None;
    };
    let timestamp = film.keep(date)?;
    // SAFETY: same sample; its image is retained by the binding.
    let image = unsafe { sample.image_buffer() }?;
    let frame = pixels::read_frame(&image, timestamp);
    let frame = match frame {
        Ok(frame) if is_bt601(&image) => to_bt709(&frame),
        read => read,
    };
    let frame = frame.inspect_err(|error| tracing::debug!("unreadable camera image: {error}"));
    Some((frame.ok()?, captured))
}

/// Does the system say that the colours of this image are coded in BT.601?
fn is_bt601(image: &CVImageBuffer) -> bool {
    // SAFETY: constants of CoreVideo.
    let (key, bt601) = unsafe {
        (
            kCVImageBufferYCbCrMatrixKey,
            kCVImageBufferYCbCrMatrix_ITU_R_601_4,
        )
    };
    // The function that replaces it only exists since macOS 12.
    #[expect(deprecated)]
    // SAFETY: live buffer; the mode of the attachment is not asked for.
    let matrix = unsafe { image.get_attachment(key, null_mut()) };
    let matrix = matrix.and_then(|matrix| matrix.downcast::<CFString>().ok());
    matrix.is_some_and(|matrix| *matrix == *bt601)
}

/// Time of the clock that dates the images of `session`, in nanoseconds. That
/// of the Mac if it names none: if it were another one, its images would only
/// look older.
fn clock(session: &AVCaptureSession) -> Option<i128> {
    // SAFETY: Apple's documentation reads this property from the callback of
    // the images; the older name serves before macOS 12.3.
    let named = unsafe {
        if session.respondsToSelector(sel!(synchronizationClock)) {
            session.synchronizationClock()
        } else {
            #[expect(deprecated)]
            session.masterClock()
        }
    };
    // SAFETY: live clocks, readable from any thread; the one of the Mac always
    // exists.
    nanos(unsafe {
        match named {
            Some(clock) => clock.time(),
            None => CMClock::host_time_clock().time(),
        }
    })
}

fn nanos(time: CMTime) -> Option<i128> {
    let valid = time.flags.contains(CMTimeFlags::Valid);
    cf::nanos(time.value, time.timescale, valid)
}

#[cfg(test)]
mod tests {
    use std::ptr::{NonNull, null};
    use std::time::Duration;

    use disvoice_client_core::media::{ColorRange, FrameSize};
    use objc2_core_foundation::CFRetained;
    use objc2_core_media::{
        CMSampleTimingInfo, CMVideoFormatDescription, CMVideoFormatDescriptionCreateForImageBuffer,
    };
    use objc2_core_video::{CVAttachmentMode, CVPixelBuffer, CVPixelBufferCreate};

    use super::*;
    use crate::share::macos::nv12::FORMAT_FULL_RANGE;

    fn frame(luma: u8) -> VideoFrame {
        let size = FrameSize::new(64, 36).unwrap();
        let mut data = vec![luma; size.nv12_len()];
        data[0] = 200;
        VideoFrame::new(size, ColorRange::Full, Duration::ZERO, data).unwrap()
    }

    /// Sample as a camera would give it, dated `date`.
    fn sample(frame: &VideoFrame, date: CMTime) -> CFRetained<CMSampleBuffer> {
        let (mut buffer, mut format, mut sample) =
            (null_mut(), null::<CMVideoFormatDescription>(), null_mut());
        // SAFETY: valid outputs; each object is created (+1), checked not to
        // be null, then owned by its `CFRetained`; `timing` outlives the call
        // that copies it.
        unsafe {
            CVPixelBufferCreate(
                None,
                frame.size().width() as usize,
                frame.size().height() as usize,
                FORMAT_FULL_RANGE,
                None,
                NonNull::from(&mut buffer),
            );
            let buffer: CFRetained<CVPixelBuffer> =
                CFRetained::from_raw(NonNull::new(buffer).unwrap());
            pixels::write_frame(frame, &buffer).unwrap();
            CMVideoFormatDescriptionCreateForImageBuffer(None, &buffer, NonNull::from(&mut format));
            let format = CFRetained::from_raw(NonNull::new(format.cast_mut()).unwrap());
            let mut timing = CMSampleTimingInfo {
                duration: CMTime::new(1, 30),
                presentationTimeStamp: date,
                decodeTimeStamp: date,
            };
            CMSampleBuffer::create_for_image_buffer(
                None,
                &buffer,
                true,
                None,
                null_mut(),
                &format,
                NonNull::from(&mut timing),
                NonNull::from(&mut sample),
            );
            CFRetained::from_raw(NonNull::new(sample).unwrap())
        }
    }

    fn at_ms(value: i64) -> CMTime {
        // SAFETY: plain computation.
        unsafe { CMTime::new(value, 1_000) }
    }

    /// F486, F471: the image comes out as it is, never mirrored, with an
    /// instant that comes from the date of the system, not from its arrival.
    #[test]
    fn an_image_is_read_with_the_instant_of_its_capture() {
        let now = Instant::now() + Duration::from_secs(3_600);
        let (image, mut film) = (frame(50), Film::new(30));
        let mut read_at = |date, clock: i64| {
            let clock = i128::from(clock) * 1_000_000;
            read(&sample(&image, date), &mut film, now, clock)
        };
        let (first, captured) = read_at(at_ms(10_000), 10_040).unwrap();
        assert_eq!(first.data(), image.data());
        assert_eq!(first.timestamp(), Duration::ZERO);
        let late = now - Duration::from_millis(40);
        assert!(captured <= late && captured > late - Duration::from_millis(200));
        let (second, captured) = read_at(at_ms(10_033), 10_533).unwrap();
        assert_eq!(second.timestamp(), Duration::from_millis(33));
        assert!(captured <= now - Duration::from_millis(500));

        // Without a date, an image could be anything: left out.
        let undated = CMTime {
            flags: CMTimeFlags::empty(),
            ..at_ms(10_066)
        };
        assert!(read_at(undated, 10_070).is_none());
    }

    /// The colours are converted for an image said to be in BT.601 only.
    #[test]
    fn only_old_colours_are_converted() {
        let mut data = vec![90; FrameSize::new(64, 36).unwrap().nv12_len()];
        data[0] = 91;
        let size = FrameSize::new(64, 36).unwrap();
        let image = VideoFrame::new(size, ColorRange::Full, Duration::ZERO, data).unwrap();
        let sample = sample(&image, at_ms(5));
        let now = Instant::now() + Duration::from_secs(3_600);
        let read = || read(&sample, &mut Film::new(30), now, 5_000_000).unwrap().0;
        assert_eq!(read().data(), image.data());
        // SAFETY: live sample and buffer; the value is of the type of the key.
        unsafe {
            sample.image_buffer().unwrap().set_attachment(
                kCVImageBufferYCbCrMatrixKey,
                kCVImageBufferYCbCrMatrix_ITU_R_601_4,
                CVAttachmentMode::ShouldPropagate,
            );
        }
        assert_eq!(read().data(), to_bt709(&image).unwrap().data());
        assert_ne!(read().data(), image.data());
    }

    /// A session without a camera names no clock: that of the Mac serves.
    #[test]
    fn there_is_always_a_clock() {
        // SAFETY: plain constructor; the session is never started.
        let session = unsafe { AVCaptureSession::new() };
        let before = clock(&session).unwrap();
        assert!(clock(&session).unwrap() >= before);
    }
}
