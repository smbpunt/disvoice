//! Camera that films: an `AVCaptureSession` with one input and one output of
//! NV12 images. Turned off when dropped, which waits for it (F486).

use std::sync::{Arc, OnceLock};

use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use disvoice_client_core::media::{CameraError, CameraSink, CaptureRequest, FrameSize, MediaError};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject};
use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceFormat, AVCaptureDeviceInput,
    AVCaptureDeviceWasDisconnectedNotification, AVCaptureSession, AVCaptureSessionErrorKey,
    AVCaptureSessionRuntimeErrorNotification, AVCaptureSessionWasInterruptedNotification,
    AVCaptureVideoDataOutput,
};
use objc2_core_foundation::CFString;
use objc2_core_media::{CMTime, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::kCVPixelBufferPixelFormatTypeKey;
use objc2_foundation::{NSDictionary, NSError, NSNotification, NSNumber, NSString};

use super::failure;
use super::list::identifier;
use super::observers::Observers;
use super::receiver::Receiver;
use crate::camera::format::{Format, Rate, RateRange, choose, rate};
use crate::share::macos::nv12::{FORMAT_FULL_RANGE, FORMAT_VIDEO_RANGE};

/// What ended the session without us.
enum Cut {
    /// An error, given or not.
    Failed(Option<Retained<NSError>>),
    /// Another application took the camera.
    Taken,
}

/// First cut of a session, if there was one.
type FirstCut = Arc<OnceLock<Cut>>;

/// Camera open; dropped, it is off.
pub(super) struct Capture {
    session: Retained<AVCaptureSession>,
    output: Retained<AVCaptureVideoDataOutput>,
    /// Queue of the images.
    queue: DispatchRetained<DispatchQueue>,
    /// Held here: the output does not keep it.
    _receiver: Retained<Receiver>,
    observers: Observers,
}

// SAFETY: Apple asks to start and stop a session off the main thread, from any
// one; these objects are used by the owner of the `Capture` alone, and the
// receiver by the queue, emptied before they are released.
unsafe impl Send for Capture {}

impl Drop for Capture {
    fn drop(&mut self) {
        // Its end is wanted: nothing to announce any more.
        self.observers = Observers::default();
        // SAFETY: live objects; the queue may only be absent with the
        // delegate. `stopRunning` returns once the camera is off, and does
        // nothing on a session that never ran.
        unsafe {
            self.output.setSampleBufferDelegate_queue(None, None);
            self.session.stopRunning();
            for input in self.session.inputs().to_vec() {
                self.session.removeInput(&input);
            }
        }
        // The image being copied, if any, ends here.
        self.queue.exec_sync(|| {});
    }
}

impl Capture {
    /// Opens `device`; the access must be granted, or creating its input would
    /// ask the user. `sink` is told if the camera goes away.
    pub(super) fn open(
        device: &AVCaptureDevice,
        request: CaptureRequest,
        sink: CameraSink,
    ) -> Result<Self, MediaError> {
        let failed = |step, error: Option<&NSError>| failure::opening(device, step, error);
        let (format, frame) =
            setting(device, request).ok_or_else(|| failed("no usable format", None))?;
        // SAFETY: live device; an error is returned, not raised.
        let input = unsafe { AVCaptureDeviceInput::deviceInputWithDevice_error(device) }
            .map_err(|error| failed("input", Some(&error)))?;
        let mut capture = Self::plug(&input, request, sink.clone())
            .ok_or_else(|| failed("input refused by the session", None))?;
        let cut = FirstCut::default();
        capture.observe(device, &sink, &cut);
        // Under this lock until the session runs, or macOS puts its own format
        // back.
        let locked = Locked::new(device).map_err(|error| failed("lock", Some(&error)))?;
        // SAFETY: device locked; `format` is one of its own, and `frame` one
        // of the durations this format announces.
        unsafe {
            device.setActiveFormat(&format);
            if let Some(frame) = frame {
                device.setActiveVideoMinFrameDuration(frame);
            }
        }
        // Given up in the meantime: not turned on at all.
        if sink.is_closed() {
            return Err(MediaError::Stopped);
        }
        // SAFETY: session configured, and off the main thread; returns once
        // the camera films, or could not.
        let running = unsafe {
            capture.session.startRunning();
            capture.session.isRunning()
        };
        drop(locked);
        match cut.get() {
            None if running => Ok(capture),
            Some(Cut::Taken) => Err(CameraError::Busy.into()),
            Some(Cut::Failed(error)) => Err(failed("not started", error.as_deref())),
            None => Err(failed("not started", None)),
        }
    }

    /// Session between `input` and `sink`, not started; `None` if it refuses
    /// one of its ends.
    fn plug(
        input: &AVCaptureDeviceInput,
        request: CaptureRequest,
        sink: CameraSink,
    ) -> Option<Self> {
        // SAFETY: plain constructors.
        let (session, output) =
            unsafe { (AVCaptureSession::new(), AVCaptureVideoDataOutput::new()) };
        let receiver = Receiver::new(session.clone(), sink, request.frame_rate);
        let queue = DispatchQueue::new("disvoice.camera", DispatchQueueAttr::SERIAL);
        let settings = nv12_settings(&output)?;
        // SAFETY: serial queue, as asked; the receiver outlives the output's
        // use of it (`Drop`). Inputs and outputs are added once the session
        // accepts them, between `begin` and `commit`, always paired.
        let plugged = unsafe {
            output.setVideoSettings(Some(&settings));
            output.setAlwaysDiscardsLateVideoFrames(true);
            let delegate = ProtocolObject::from_ref(&*receiver);
            output.setSampleBufferDelegate_queue(Some(delegate), Some(&queue));
            session.beginConfiguration();
            let accepted = session.canAddInput(input) && {
                session.addInput(input);
                session.canAddOutput(&output)
            };
            if accepted {
                session.addOutput(&output);
            }
            session.commitConfiguration();
            accepted
        };
        // Built even if refused: its drop undoes the above.
        let capture = Self {
            session,
            output,
            queue,
            _receiver: receiver,
            observers: Observers::default(),
        };
        plugged.then_some(capture)
    }

    /// Follows what ends the camera without us: an error, another application
    /// that takes it, or its cable.
    fn observe(&mut self, device: &AVCaptureDevice, sink: &CameraSink, cut: &FirstCut) {
        let session: &AnyObject = &self.session;
        let (ended, failed) = (sink.clone(), Arc::clone(cut));
        let on_error = move |notification: &NSNotification| {
            let error = session_error(notification);
            let code = error.as_ref().map(|error| error.code());
            tracing::warn!("camera stopped by the system: error {code:?}");
            let _ = failed.set(Cut::Failed(error));
            ended.end();
        };
        let (interrupted, taken) = (sink.clone(), Arc::clone(cut));
        let on_interruption = move |_: &NSNotification| {
            tracing::info!("camera interrupted by the system");
            let _ = taken.set(Cut::Taken);
            interrupted.end();
        };
        let (unplugged, key) = (sink.clone(), identifier(device));
        let on_disconnection = move |notification: &NSNotification| {
            let gone = notification.object();
            let gone = gone.and_then(|gone| gone.downcast::<AVCaptureDevice>().ok());
            if gone.is_some_and(|gone| identifier(&gone) == key) {
                tracing::info!("camera unplugged");
                unplugged.end();
            }
        };
        // SAFETY: constants of AVFoundation.
        let (error, interruption, disconnection) = unsafe {
            (
                AVCaptureSessionRuntimeErrorNotification,
                AVCaptureSessionWasInterruptedNotification,
                AVCaptureDeviceWasDisconnectedNotification,
            )
        };
        let observers = &mut self.observers;
        observers.add(error, Some(session), on_error);
        observers.add(interruption, Some(session), on_interruption);
        observers.add(disconnection, None, on_disconnection);
    }
}

/// Device whose setting is ours; given back when dropped.
struct Locked<'a>(&'a AVCaptureDevice);

impl<'a> Locked<'a> {
    fn new(device: &'a AVCaptureDevice) -> Result<Self, Retained<NSError>> {
        // SAFETY: live device; unlocked in `Drop`.
        unsafe { device.lockForConfiguration() }.map(|()| Self(device))
    }
}

impl Drop for Locked<'_> {
    fn drop(&mut self) {
        // SAFETY: locked in `new`.
        unsafe { self.0.unlockForConfiguration() };
    }
}

/// Format of `device` that suits `request`, and the least time between two
/// images, unless it is left to the camera; `None` if none does.
fn setting(
    device: &AVCaptureDevice,
    request: CaptureRequest,
) -> Option<(Retained<AVCaptureDeviceFormat>, Option<CMTime>)> {
    // SAFETY: reads a property of a live object.
    let formats = unsafe { device.formats() }.to_vec();
    // A size the chain cannot carry is not offered.
    let (formats, read): (Vec<_>, Vec<_>) = formats
        .into_iter()
        .filter_map(|format| describe(&format).map(|read| (format, read)))
        .unzip();
    let format = formats.into_iter().nth(choose(&read, request)?)?;
    let frame = frame_duration(&format, request.frame_rate);
    Some((format, frame))
}

fn describe(format: &AVCaptureDeviceFormat) -> Option<Format> {
    // SAFETY: reads the description of a live format, a video one: the device
    // was listed as such.
    let size = unsafe { CMVideoFormatDescriptionGetDimensions(&format.formatDescription()) };
    let side = |side: i32| u32::try_from(side).unwrap_or(0);
    let size = FrameSize::new(side(size.width), side(size.height)).ok()?;
    let max_rate = rates(format).into_iter().map(|range| range.max);
    Some(Format {
        size,
        max_rate: max_rate.fold(0.0, f64::max),
    })
}

fn rates(format: &AVCaptureDeviceFormat) -> Vec<RateRange> {
    // SAFETY: reads properties of live objects.
    let ranges = unsafe { format.videoSupportedFrameRateRanges() }.to_vec();
    let read = ranges.iter().map(|range| unsafe {
        // SAFETY: same.
        RateRange {
            min: range.minFrameRate(),
            max: range.maxFrameRate(),
        }
    });
    read.collect()
}

/// Least time between two images for `frame_rate`: a value the format accepts,
/// any other raises an Objective-C exception.
fn frame_duration(format: &AVCaptureDeviceFormat, frame_rate: u32) -> Option<CMTime> {
    match rate(&rates(format), frame_rate)? {
        // SAFETY: reads properties of live objects.
        Rate::TopOf(position) => unsafe {
            let ranges = format.videoSupportedFrameRateRanges().to_vec();
            ranges.get(position).map(|range| range.minFrameDuration())
        },
        // SAFETY: plain computation.
        Rate::Wanted => Some(unsafe { CMTime::new(1, i32::try_from(frame_rate).ok()?) }),
    }
}

/// Images in NV12 at the size of the camera, in full range if the output can;
/// `None` if it gives no NV12 (another value raises an exception).
fn nv12_settings(
    output: &AVCaptureVideoDataOutput,
) -> Option<Retained<NSDictionary<NSString, AnyObject>>> {
    // SAFETY: reads a property of a live object.
    let known = unsafe { output.availableVideoCVPixelFormatTypes() }.to_vec();
    let known: Vec<u32> = known.iter().map(|format| format.as_u32()).collect();
    let mut wanted = [FORMAT_FULL_RANGE, FORMAT_VIDEO_RANGE].into_iter();
    let format = NSNumber::new_u32(wanted.find(|format| known.contains(format))?);
    // SAFETY: constant of CoreVideo; `CFString` and `NSString` are the same
    // object for the system ("toll-free bridged").
    let key: &NSString = unsafe {
        &*std::ptr::from_ref::<CFString>(kCVPixelBufferPixelFormatTypeKey).cast::<NSString>()
    };
    let format: &AnyObject = &format;
    Some(NSDictionary::from_slices(&[key], &[format]))
}

/// Error a session gives with its notification.
fn session_error(notification: &NSNotification) -> Option<Retained<NSError>> {
    let info = notification.userInfo()?;
    // SAFETY: constant of AVFoundation.
    let key: &AnyObject = unsafe { AVCaptureSessionErrorKey };
    info.objectForKey(key)?.downcast::<NSError>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The output gives NV12: checked without a camera, on an output plugged
    /// into nothing.
    #[test]
    fn the_images_are_asked_in_full_range_nv12() {
        // SAFETY: plain constructor.
        let output = unsafe { AVCaptureVideoDataOutput::new() };
        let settings = nv12_settings(&output).unwrap();
        // SAFETY: `settings` holds one entry of the type expected.
        unsafe { output.setVideoSettings(Some(&settings)) };
        let format = settings.allValues().to_vec().remove(0);
        let format = format.downcast::<NSNumber>().unwrap();
        assert_eq!(format.as_u32(), FORMAT_FULL_RANGE);
    }
}
