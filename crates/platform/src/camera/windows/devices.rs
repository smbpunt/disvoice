//! Cameras plugged in (F453): read from their description, never opened. The
//! only place that opens one, for `capture`.

use disvoice_client_core::media::{CameraError, CameraKey, CameraOption, MediaError};
use windows::Win32::Media::MediaFoundation::{
    IMFActivate, IMFMediaSource, MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE, MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
    MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::core::{GUID, PWSTR};

use super::capture::Device;
use super::failure::{Failed, at};
use super::library::Session;
use crate::share::windows::com::failed;

/// Cameras described by the system, none being opened.
fn activates(session: &Session) -> Result<Vec<IMFActivate>, MediaError> {
    let wanted = session.api().create_attributes(1)?;
    // SAFETY: attribute and value of the type expected.
    unsafe {
        wanted.SetGUID(
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE,
            &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_GUID,
        )
    }
    .map_err(failed("kind of the devices"))?;
    let found = session.devices(&wanted);
    found.map_err(failed("MFEnumDeviceSources"))
}

/// Text attribute of a device.
fn text(activate: &IMFActivate, key: &GUID) -> Option<String> {
    let (mut value, mut length) = (PWSTR::null(), 0u32);
    // SAFETY: local outputs; the string, allocated by the call, is copied then
    // freed once.
    unsafe {
        activate
            .GetAllocatedString(key, &mut value, &mut length)
            .ok()?;
        let text = String::from_utf16_lossy(value.as_wide());
        CoTaskMemFree(Some(value.0.cast_const().cast()));
        Some(text)
    }
}

/// Symbolic link of its driver: the same after a restart or once plugged in
/// again to the same port.
fn link(activate: &IMFActivate) -> Option<String> {
    text(
        activate,
        &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK,
    )
}

/// Cameras to offer.
pub(super) fn options(session: &Session) -> Result<Vec<CameraOption>, MediaError> {
    let option = |activate: IMFActivate| {
        let key = CameraKey::new(&link(&activate)?);
        let name = text(&activate, &MF_DEVSOURCE_ATTRIBUTE_FRIENDLY_NAME)?;
        Some(CameraOption { key, name })
    };
    Ok(activates(session)?.into_iter().filter_map(option).collect())
}

/// Camera of the list, by its identifier.
pub(super) struct Listed(pub(super) CameraKey);

impl Listed {
    fn find(&self, session: &Session) -> Result<Option<IMFActivate>, MediaError> {
        let mut found = activates(session)?.into_iter();
        Ok(found.find(|activate| link(activate).is_some_and(|link| link == self.0.as_str())))
    }

    /// Is it plugged in?
    pub(super) fn is_listed(&self, session: &Session) -> Result<bool, MediaError> {
        self.find(session).map(|found| found.is_some())
    }
}

impl Device for Listed {
    fn open(&self, session: &Session) -> Result<IMFMediaSource, Failed> {
        let activate = self.find(session)?.ok_or(CameraError::Gone)?;
        // SAFETY: live object, on the thread that got it.
        unsafe { activate.ActivateObject::<IMFMediaSource>() }.map_err(at("activation"))
    }

    fn is_present(&self, session: &Session) -> bool {
        // Unknown: not said to be gone.
        self.is_listed(session).unwrap_or(true)
    }
}
