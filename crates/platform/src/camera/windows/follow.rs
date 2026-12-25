//! Cameras that come and go (F453): notices of the system, without a window.
//! `CM_Register_Notification` is resolved at run time, like Media Foundation:
//! the client imports nothing more.

use std::ffi::c_void;

use disvoice_client_core::media::{CamerasChanged, MediaError};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_NOTIFY_ACTION, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER, CM_NOTIFY_FILTER_0,
    CM_NOTIFY_FILTER_0_0, CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CONFIGRET, CR_SUCCESS,
    HCMNOTIFICATION, PCM_NOTIFY_CALLBACK,
};
use windows::core::{GUID, s, w};

use crate::share::windows::com::failed;
use crate::share::windows::mfplat::{load, symbol};

/// `KSCATEGORY_CAPTURE`, the one Microsoft names to follow a camera, and
/// `KSCATEGORY_VIDEO_CAMERA`: a camera may only be in one of them.
const CATEGORIES: [GUID; 2] = [
    GUID::from_u128(0x65e8773d_8f56_11d0_a3b9_00a0c9223196),
    GUID::from_u128(0xe5323777_f976_4f5b_9b55_b94699c46e44),
];

type RegisterFn = unsafe extern "system" fn(
    *const CM_NOTIFY_FILTER,
    *const c_void,
    PCM_NOTIFY_CALLBACK,
    *mut HCMNOTIFICATION,
) -> CONFIGRET;
type UnregisterFn = unsafe extern "system" fn(HCMNOTIFICATION) -> CONFIGRET;

/// Calls a function at each change, until dropped.
pub(super) struct Follower {
    unregister: UnregisterFn,
    notices: Vec<HCMNOTIFICATION>,
    /// Read by the notices, by its address: freed after them.
    changed: Box<CamerasChanged>,
}

// SAFETY: the handles may be closed from any thread, and `changed` is `Send`
// and `Sync`.
unsafe impl Send for Follower {}

impl Follower {
    pub(super) fn new(changed: CamerasChanged) -> Result<Self, MediaError> {
        let module = load(w!("cfgmgr32.dll")).map_err(failed("cfgmgr32.dll"))?;
        // SAFETY: signatures copied from the `link!` macros of `windows` 0.62.2
        // (`Win32/Devices/DeviceAndDriverInstallation/mod.rs`); the library is
        // never unloaded.
        let (register, unregister) = unsafe {
            (
                symbol::<RegisterFn>(module, s!("CM_Register_Notification"))?,
                symbol::<UnregisterFn>(module, s!("CM_Unregister_Notification"))?,
            )
        };
        let mut follower = Self {
            unregister,
            notices: Vec::new(),
            changed: Box::new(changed),
        };
        for category in CATEGORIES {
            let filter = CM_NOTIFY_FILTER {
                cbSize: size_of::<CM_NOTIFY_FILTER>() as u32,
                FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
                u: CM_NOTIFY_FILTER_0 {
                    DeviceInterface: CM_NOTIFY_FILTER_0_0 {
                        ClassGuid: category,
                    },
                },
                ..Default::default()
            };
            let mut notice = HCMNOTIFICATION::default();
            let context = std::ptr::from_ref(&*follower.changed).cast();
            // SAFETY: filter read during the call; the context lives in its
            // box until the notice is closed (`Drop`), which waits for the
            // calls under way.
            let result = unsafe { register(&filter, context, Some(on_notice), &mut notice) };
            if result != CR_SUCCESS {
                let code = result.0;
                let error = format!("CM_Register_Notification: {code}");
                return Err(MediaError::Unavailable(error));
            }
            follower.notices.push(notice);
        }
        Ok(follower)
    }
}

impl Drop for Follower {
    fn drop(&mut self) {
        for notice in self.notices.drain(..) {
            // SAFETY: handle given by a successful registration, closed once.
            unsafe { (self.unregister)(notice) };
        }
    }
}

/// Called by the system from one of its threads.
unsafe extern "system" fn on_notice(
    _notice: HCMNOTIFICATION,
    context: *const c_void,
    _action: CM_NOTIFY_ACTION,
    _event: *const CM_NOTIFY_EVENT_DATA,
    _size: u32,
) -> u32 {
    // SAFETY: address of `Follower::changed`, freed after the last call.
    let changed = unsafe { &*context.cast::<CamerasChanged>() };
    changed();
    // `ERROR_SUCCESS`, whatever the notice.
    0
}
