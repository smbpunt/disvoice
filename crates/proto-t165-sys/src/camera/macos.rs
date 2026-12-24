//! AVFoundation. Listing asks nothing and lights nothing; creating an
//! `AVCaptureDeviceInput` asks for the access if it was never asked.

use std::ptr::NonNull;
use std::sync::Mutex;
use std::sync::mpsc::Sender;

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchQueueAttr, DispatchRetained};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_av_foundation::{
    AVAuthorizationStatus, AVCaptureConnection, AVCaptureDevice, AVCaptureDeviceDiscoverySession,
    AVCaptureDeviceFormat, AVCaptureDeviceInput, AVCaptureDevicePosition,
    AVCaptureDeviceTypeBuiltInWideAngleCamera, AVCaptureDeviceTypeContinuityCamera,
    AVCaptureDeviceTypeExternal, AVCaptureDeviceWasDisconnectedNotification, AVCaptureOutput,
    AVCaptureSession, AVCaptureSessionRuntimeErrorNotification,
    AVCaptureSessionWasInterruptedNotification, AVCaptureVideoDataOutput,
    AVCaptureVideoDataOutputSampleBufferDelegate, AVMediaTypeVideo,
};
use objc2_core_foundation::CFString;
use objc2_core_media::{CMSampleBuffer, CMTime, CMVideoFormatDescriptionGetDimensions};
use objc2_core_video::{
    CVPixelBuffer, CVPixelBufferGetBaseAddressOfPlane, CVPixelBufferGetBytesPerRowOfPlane,
    CVPixelBufferGetHeight, CVPixelBufferGetPixelFormatType, CVPixelBufferGetWidth,
    CVPixelBufferLockBaseAddress, CVPixelBufferLockFlags, CVPixelBufferUnlockBaseAddress,
    kCVPixelBufferHeightKey, kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSNotification, NSNotificationCenter, NSNumber, NSString,
};

use super::{Access, CameraEvent, CameraInfo, Nv12};
use crate::format::{CameraFormat, choose};

const FULL_RANGE: u32 = u32::from_be_bytes(*b"420f");

fn devices() -> Vec<Retained<AVCaptureDevice>> {
    // SAFETY: constants of AVFoundation; a discovery opens no device.
    unsafe {
        let kinds = NSArray::from_slice(&[
            AVCaptureDeviceTypeBuiltInWideAngleCamera,
            AVCaptureDeviceTypeExternal,
            AVCaptureDeviceTypeContinuityCamera,
        ]);
        let session = AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &kinds,
            AVMediaTypeVideo,
            AVCaptureDevicePosition::Unspecified,
        );
        session.devices().to_vec()
    }
}

fn formats(device: &AVCaptureDevice) -> Vec<(Retained<AVCaptureDeviceFormat>, CameraFormat)> {
    // SAFETY: reads the description of each format.
    unsafe {
        device
            .formats()
            .to_vec()
            .into_iter()
            .map(|format| {
                let description = format.formatDescription();
                let size = CMVideoFormatDescriptionGetDimensions(&description);
                let max_fps = format
                    .videoSupportedFrameRateRanges()
                    .to_vec()
                    .iter()
                    .map(|range| range.maxFrameRate())
                    .fold(0.0, f64::max);
                let read = CameraFormat {
                    width: size.width.max(0) as u32,
                    height: size.height.max(0) as u32,
                    max_fps,
                    code: description.media_sub_type(),
                };
                (format, read)
            })
            .collect()
    }
}

pub fn list() -> Result<Vec<CameraInfo>, String> {
    Ok(devices()
        .iter()
        .map(|device| CameraInfo {
            // SAFETY: reads two properties.
            id: unsafe { device.uniqueID() }.to_string(),
            // SAFETY: same.
            name: unsafe { device.localizedName() }.to_string(),
            formats: formats(device).into_iter().map(|(_, format)| format).collect(),
        })
        .collect())
}

pub fn access() -> Access {
    // SAFETY: constant; reads the state, asks nothing.
    let status = unsafe {
        AVMediaTypeVideo.map(|video| AVCaptureDevice::authorizationStatusForMediaType(video))
    };
    match status {
        Some(AVAuthorizationStatus::NotDetermined) => Access::Unasked,
        Some(AVAuthorizationStatus::Authorized) => Access::Granted,
        _ => Access::Denied,
    }
}

pub fn ask(done: impl Fn(bool) + Send + 'static) {
    let block = RcBlock::new(move |granted: Bool| done(granted.as_bool()));
    // SAFETY: constant; the block is copied by the system.
    unsafe {
        if let Some(video) = AVMediaTypeVideo {
            AVCaptureDevice::requestAccessForMediaType_completionHandler(video, &block);
        }
    }
}

/// What else the system says of a camera.
pub fn state(id: &str) -> String {
    let Some(device) = find(id) else {
        return "absente".into();
    };
    // SAFETY: reads properties; those of the effects exist since macOS 14.
    unsafe {
        format!(
            "utilisée par une autre application : {} ; suspendue : {} ; branchée : {} ; effets de gestes : {}",
            device.isInUseByAnotherApplication(),
            device.isSuspended(),
            device.isConnected(),
            AVCaptureDevice::reactionEffectGesturesEnabled(),
        )
    }
}

pub fn open_settings() {
    let page = "x-apple.systempreferences:com.apple.preference.security?Privacy_Camera";
    let _ = std::process::Command::new("open").arg(page).spawn();
}

fn find(id: &str) -> Option<Retained<AVCaptureDevice>> {
    // SAFETY: looks a device up, opens nothing.
    unsafe { AVCaptureDevice::deviceWithUniqueID(&NSString::from_str(id)) }
}

struct Ivars {
    out: Mutex<Sender<CameraEvent>>,
}

define_class!(
    // SAFETY: `NSObject` has no rule for its subclasses; no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Ivars]
    struct Receiver;

    // SAFETY: no method of its own.
    unsafe impl NSObjectProtocol for Receiver {}

    // SAFETY: signature of the protocol.
    unsafe impl AVCaptureVideoDataOutputSampleBufferDelegate for Receiver {
        #[unsafe(method(captureOutput:didOutputSampleBuffer:fromConnection:))]
        fn output(&self, _: &AVCaptureOutput, sample: &CMSampleBuffer, _: &AVCaptureConnection) {
            // SAFETY: the sample is lent during the call, its image is
            // retained by the binding.
            if let Some(image) = unsafe { sample.image_buffer() }
                && let Some(image) = copy(&image)
                && let Ok(out) = self.ivars().out.lock()
            {
                let _ = out.send(CameraEvent::Image(image));
            }
        }
    }
);

impl Receiver {
    fn new(out: Sender<CameraEvent>) -> Retained<Self> {
        let this: Allocated<Self> = Self::alloc();
        let this = this.set_ivars(Ivars { out: Mutex::new(out) });
        // SAFETY: designated initialiser of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

/// Copies an NV12 image out of the system.
fn copy(buffer: &CVPixelBuffer) -> Option<Nv12> {
    let (width, height) = (CVPixelBufferGetWidth(buffer), CVPixelBufferGetHeight(buffer));
    let (width, height) = (width & !1, height & !1);
    let format = CVPixelBufferGetPixelFormatType(buffer);
    // SAFETY: live buffer, unlocked below with the same option.
    if unsafe { CVPixelBufferLockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) } != 0 {
        return None;
    }
    let mut data = Vec::with_capacity(width * height * 3 / 2);
    for (plane, rows) in [(0, height), (1, height / 2)] {
        let base = CVPixelBufferGetBaseAddressOfPlane(buffer, plane).cast::<u8>();
        let stride = CVPixelBufferGetBytesPerRowOfPlane(buffer, plane);
        if base.is_null() || stride < width {
            break;
        }
        for row in 0..rows {
            // SAFETY: locked buffer, `rows` rows of `stride >= width` bytes.
            data.extend_from_slice(unsafe {
                std::slice::from_raw_parts(base.add(row * stride), width)
            });
        }
    }
    // SAFETY: locked above.
    unsafe { CVPixelBufferUnlockBaseAddress(buffer, CVPixelBufferLockFlags::ReadOnly) };
    (data.len() == width * height * 3 / 2).then_some(Nv12 {
        width: width as u32,
        height: height as u32,
        full_range: format == FULL_RANGE,
        data,
    })
}

/// Open camera; dropping it stops it, then waits for the last image.
pub struct Camera {
    session: Retained<AVCaptureSession>,
    output: Retained<AVCaptureVideoDataOutput>,
    device: Retained<AVCaptureDevice>,
    queue: DispatchRetained<DispatchQueue>,
    _receiver: Retained<Receiver>,
    observers: Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>,
}

// SAFETY: `AVCaptureSession` is made to be started and stopped off the main
// thread; everything here is used by one thread at a time.
unsafe impl Send for Camera {}

impl Drop for Camera {
    fn drop(&mut self) {
        let center = NSNotificationCenter::defaultCenter();
        for observer in &self.observers {
            // SAFETY: observer returned by this center.
            unsafe { center.removeObserver(observer.as_ref()) };
        }
        // SAFETY: live session; `stopRunning` waits for the stop. Without a
        // delegate, then with its queue empty, no image comes any more.
        unsafe {
            self.output.setSampleBufferDelegate_queue(None, None);
            self.session.stopRunning();
            for input in self.session.inputs().to_vec() {
                self.session.removeInput(&input);
            }
        }
        self.queue.exec_sync(|| {});
    }
}

impl Camera {
    /// Opens a camera at the format just above `wanted`, never on the main
    /// thread: it takes hundreds of milliseconds. The system reduces the
    /// image into `wanted`, keeping its shape. Also returns what was done.
    pub fn open(
        id: &str,
        wanted: (u32, u32),
        fps: f64,
        out: Sender<CameraEvent>,
    ) -> Result<(Self, String), String> {
        if access() != Access::Granted {
            // Going on would show the system's question, or give black images.
            return Err(format!("accès : {:?}", access()));
        }
        let device = find(id).ok_or("caméra débranchée")?;
        let known = formats(&device);
        let read: Vec<CameraFormat> = known.iter().map(|(_, format)| *format).collect();
        let index = choose(&read, wanted.0, wanted.1, fps).ok_or("aucun format")?;
        let (format, chosen) = &known[index];
        let size = fit((chosen.width, chosen.height), wanted);
        // SAFETY: calls in the order asked by AVFoundation: input and output
        // added between `begin` and `commit`, then the format, under the lock
        // of the device kept until the session runs (macOS sets the format
        // back to the preset of the session otherwise).
        unsafe {
            let input = AVCaptureDeviceInput::deviceInputWithDevice_error(&device)
                .map_err(|error| error.localizedDescription().to_string())?;
            let session = AVCaptureSession::new();
            let output = AVCaptureVideoDataOutput::new();
            output.setVideoSettings(Some(&settings(size)));
            output.setAlwaysDiscardsLateVideoFrames(true);
            let queue = DispatchQueue::new("disvoice.camera", DispatchQueueAttr::SERIAL);
            let receiver = Receiver::new(out.clone());
            output.setSampleBufferDelegate_queue(
                Some(ProtocolObject::from_ref(&*receiver)),
                Some(&queue),
            );
            session.beginConfiguration();
            if !session.canAddInput(&input) || !session.canAddOutput(&output) {
                session.commitConfiguration();
                return Err("caméra refusée par la session".into());
            }
            session.addInput(&input);
            session.addOutput(&output);
            session.commitConfiguration();
            device
                .lockForConfiguration()
                .map_err(|error| error.localizedDescription().to_string())?;
            device.setActiveFormat(format);
            if let Some(frame) = frame_duration(format, fps) {
                device.setActiveVideoMinFrameDuration(frame);
            }
            let observers = observe(&session, &device, &out);
            session.startRunning();
            device.unlockForConfiguration();
            let active = device.activeFormat().formatDescription();
            let active = CMVideoFormatDescriptionGetDimensions(&active);
            let done = format!(
                "format choisi {}x{} {} à {:.0} images/s, réellement actif {}x{}, sortie demandée {}x{}, en marche {}",
                chosen.width, chosen.height, super::code(chosen.code), chosen.max_fps,
                active.width, active.height, size.0, size.1, session.isRunning()
            );
            let camera = Self {
                session,
                output,
                device,
                queue,
                _receiver: receiver,
                observers,
            };
            let _ = &camera.device;
            Ok((camera, done))
        }
    }
}

/// Duration of an image at the highest rate not above `fps`: the exact value
/// given by the format, or a value of ours that lies in one of its ranges
/// (any other raises an Objective-C exception).
fn frame_duration(format: &AVCaptureDeviceFormat, fps: f64) -> Option<CMTime> {
    // SAFETY: reads the ranges of the format.
    unsafe {
        let ranges = format.videoSupportedFrameRateRanges().to_vec();
        if ranges.iter().any(|r| r.minFrameRate() <= fps && fps <= r.maxFrameRate()) {
            return Some(CMTime::new(1_000, (fps * 1_000.0) as i32));
        }
        ranges
            .iter()
            .filter(|r| r.maxFrameRate() <= fps + 0.5)
            .max_by(|a, b| a.maxFrameRate().total_cmp(&b.maxFrameRate()))
            .map(|r| r.minFrameDuration())
    }
}

/// Largest even size of the shape of `from` in `bounds`, never larger.
fn fit(from: (u32, u32), bounds: (u32, u32)) -> (u32, u32) {
    let ratio = (f64::from(bounds.0) / f64::from(from.0))
        .min(f64::from(bounds.1) / f64::from(from.1))
        .min(1.0);
    let even = |side: u32| ((f64::from(side) * ratio).round() as u32 & !1).max(2);
    (even(from.0), even(from.1))
}

/// NV12, full range, at this size.
fn settings(size: (u32, u32)) -> Retained<NSDictionary<NSString, AnyObject>> {
    // SAFETY: constants of CoreVideo; `CFString` and `NSString` are the same
    // object for the system.
    let keys = unsafe {
        [kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey, kCVPixelBufferHeightKey]
            .map(|key| &*std::ptr::from_ref::<CFString>(key).cast::<NSString>())
    };
    let numbers = [FULL_RANGE, size.0, size.1].map(NSNumber::new_u32);
    let values: Vec<&AnyObject> = numbers.iter().map(|number| -> &AnyObject { number }).collect();
    NSDictionary::from_slices(&keys, &values)
}

fn observe(
    session: &AVCaptureSession,
    device: &AVCaptureDevice,
    out: &Sender<CameraEvent>,
) -> Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>> {
    let center = NSNotificationCenter::defaultCenter();
    // SAFETY: constants of AVFoundation.
    let names = unsafe {
        [
            ("erreur de la session", AVCaptureSessionRuntimeErrorNotification, session as &AnyObject),
            ("session interrompue", AVCaptureSessionWasInterruptedNotification, session),
            ("caméra débranchée", AVCaptureDeviceWasDisconnectedNotification, device),
        ]
    };
    names
        .into_iter()
        .map(|(label, name, object)| {
            let out = Mutex::new(out.clone());
            let block = RcBlock::new(move |notification: NonNull<NSNotification>| {
                // SAFETY: lent during the call.
                let info = unsafe { notification.as_ref() }.userInfo();
                let detail = info.map_or(String::new(), |info| format!("{info:?}"));
                if let Ok(out) = out.lock() {
                    let _ = out.send(CameraEvent::Lost(format!("{label} {detail}")));
                }
            });
            // SAFETY: the block may run on any thread: a sender behind a lock.
            unsafe {
                center.addObserverForName_object_queue_usingBlock(Some(name), Some(object), None, &block)
            }
        })
        .collect()
}
