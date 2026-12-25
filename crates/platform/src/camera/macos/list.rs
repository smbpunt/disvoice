//! Cameras plugged in (F453): read from their description, never opened.

use disvoice_client_core::media::{CameraKey, CameraOption, CamerasChanged};
use objc2::rc::Retained;
use objc2_av_foundation::{
    AVCaptureDevice, AVCaptureDeviceDiscoverySession, AVCaptureDevicePosition,
    AVCaptureDeviceTypeBuiltInWideAngleCamera, AVCaptureDeviceWasConnectedNotification,
    AVCaptureDeviceWasDisconnectedNotification, AVMediaTypeVideo,
};
use objc2_foundation::NSArray;

use super::observers::Observers;

/// Cameras of the Mac, on a cable, virtual, and iPhones.
fn devices() -> Vec<Retained<AVCaptureDevice>> {
    // `AVCaptureDeviceTypeExternal` only exists since macOS 14: linked, it
    // would keep the client from starting on an older one. This one is its
    // former name, with the same value.
    #[expect(deprecated)]
    // SAFETY: constant of AVFoundation, since macOS 10.15.
    let external = unsafe { objc2_av_foundation::AVCaptureDeviceTypeExternalUnknown };
    // SAFETY: constants of AVFoundation; a discovery session only describes
    // the devices, from any thread.
    let found = unsafe {
        let kinds = NSArray::from_slice(&[AVCaptureDeviceTypeBuiltInWideAngleCamera, external]);
        AVCaptureDeviceDiscoverySession::discoverySessionWithDeviceTypes_mediaType_position(
            &kinds,
            AVMediaTypeVideo,
            AVCaptureDevicePosition::Unspecified,
        )
        .devices()
    };
    let mut devices = found.to_vec();
    // SAFETY: reads a property of a live object.
    devices.retain(|device| unsafe { device.isConnected() });
    devices
}

/// Identifier of a camera, the same after a restart or once plugged in again.
pub(super) fn identifier(device: &AVCaptureDevice) -> String {
    // SAFETY: reads a property of a live object.
    unsafe { device.uniqueID() }.to_string()
}

/// Cameras to offer.
pub(super) fn options() -> Vec<CameraOption> {
    let option = |device: Retained<AVCaptureDevice>| CameraOption {
        key: CameraKey::new(&identifier(&device)),
        // SAFETY: reads a property of a live object.
        name: unsafe { device.localizedName() }.to_string(),
    };
    devices().into_iter().map(option).collect()
}

/// The camera `key`, if it is plugged in.
pub(super) fn find(key: &CameraKey) -> Option<Retained<AVCaptureDevice>> {
    let mut devices = devices().into_iter();
    devices.find(|device| identifier(device) == key.as_str())
}

/// Calls `changed` when a camera (or a microphone, which AVFoundation does not
/// tell apart here) comes or goes, until the observers are dropped.
pub(super) fn follow(changed: CamerasChanged) -> Observers {
    let changed = std::sync::Arc::new(changed);
    // SAFETY: constants of AVFoundation.
    let names = unsafe {
        [
            AVCaptureDeviceWasConnectedNotification,
            AVCaptureDeviceWasDisconnectedNotification,
        ]
    };
    let mut observers = Observers::default();
    for name in names {
        let changed = std::sync::Arc::clone(&changed);
        observers.add(name, None, move |_| changed());
    }
    // AVFoundation only watches the devices once they were read.
    devices();
    observers
}
