//! Small Core Foundation, CoreMedia and VideoToolbox tools shared by
//! the encoder and the decoder: error statuses, session properties,
//! NV12 buffer attributes, time conversions.

use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{CMTime, CMTimeFlags};
use objc2_core_video::{
    kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
};
use objc2_video_toolbox::VTSessionSetProperty;

/// Scale of the times passed to VideoToolbox: the microsecond.
const MICROS: i32 = 1_000_000;

/// VideoToolbox statuses that mean "no H.264 codec here" (virtual
/// machine without an encoder, for example): `kVTCouldNotFindVideoEncoderErr`,
/// `kVTCouldNotFindVideoDecoderErr`, `kVTVideoEncoderNotAvailableNowErr`,
/// `kVTVideoDecoderNotAvailableNowErr`.
#[cfg(test)]
pub(crate) const CODEC_MISSING: [i32; 4] = [-12908, -12906, -12915, -12913];

/// Failure of a system call, with its status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Failure {
    pub(crate) call: &'static str,
    pub(crate) status: i32,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} : statut {}", self.call, self.status)
    }
}

impl From<Failure> for MediaError {
    fn from(failure: Failure) -> Self {
        MediaError::codec(failure)
    }
}

/// `Ok` if `status` is zero.
pub(crate) fn check(call: &'static str, status: i32) -> Result<(), Failure> {
    if status == 0 {
        Ok(())
    } else {
        Err(Failure { call, status })
    }
}

/// Core Foundation boolean (system constants, never freed).
pub(crate) fn cf_bool(value: bool) -> &'static CFType {
    CFBoolean::new(value)
}

/// Sets a property of a VideoToolbox session.
///
/// # Safety
///
/// `session` is a live VideoToolbox session (compression or
/// decompression: the system signature says no more than `CFType`),
/// `key` one of its properties, and `value` a CF object of the type `key`
/// expects (boolean, number, array, string).
pub(crate) unsafe fn set_property(
    session: &CFType,
    key: &CFString,
    value: &CFType,
) -> Result<(), Failure> {
    // SAFETY: guaranteed by the caller, see "Safety" above.
    let status = unsafe { VTSessionSetProperty(session, key, Some(value)) };
    check("VTSessionSetProperty", status)
}

/// NV12 buffer attributes backed by IOSurface: accepted formats
/// (`420v`, `420f`) and, for an encoder, the size.
pub(crate) fn nv12_attributes(
    formats: &[u32],
    size: Option<FrameSize>,
) -> CFRetained<CFDictionary<CFString, CFType>> {
    let numbers: Vec<CFRetained<CFNumber>> = formats
        .iter()
        .map(|format| CFNumber::new_i64(i64::from(*format)))
        .collect();
    let number_refs: Vec<&CFNumber> = numbers.iter().map(|number| &**number).collect();
    let format_list = objc2_core_foundation::CFArray::from_objects(&number_refs);
    let io_surface: CFRetained<CFDictionary<CFString, CFType>> = CFDictionary::empty();
    // SAFETY: `CFStringRef` constants exported by CoreVideo, valid
    // for the whole life of the process.
    let (k_format, k_io) = unsafe {
        (
            kCVPixelBufferPixelFormatTypeKey,
            kCVPixelBufferIOSurfacePropertiesKey,
        )
    };
    let mut keys: Vec<&CFString> = vec![k_format, k_io];
    let mut values: Vec<&CFType> = vec![&format_list, &io_surface];
    let dimensions = size.map(|size| {
        (
            CFNumber::new_i64(i64::from(size.width())),
            CFNumber::new_i64(i64::from(size.height())),
        )
    });
    if let Some((width, height)) = &dimensions {
        // SAFETY: `CFStringRef` constants exported by CoreVideo.
        unsafe {
            keys.push(kCVPixelBufferWidthKey);
            keys.push(kCVPixelBufferHeightKey);
        }
        values.push(width);
        values.push(height);
    }
    CFDictionary::from_slices(&keys, &values)
}

/// Instant of a frame, in microseconds, for VideoToolbox.
pub(crate) fn cm_time(timestamp: Duration) -> CMTime {
    CMTime {
        value: i64::try_from(timestamp.as_micros()).unwrap_or(i64::MAX),
        timescale: MICROS,
        flags: CMTimeFlags::Valid,
        epoch: 0,
    }
}

/// CoreMedia time (value, scale, valid?) in nanoseconds; `None`
/// for an invalid time or a zero scale.
pub(crate) fn nanos(value: i64, timescale: i32, valid: bool) -> Option<i128> {
    (valid && timescale > 0).then(|| i128::from(value) * 1_000_000_000 / i128::from(timescale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_converted_both_ways() {
        let time = cm_time(Duration::from_millis(1_500));
        assert_eq!((time.value, time.timescale), (1_500_000, MICROS));
        assert_eq!(nanos(time.value, time.timescale, true), Some(1_500_000_000));
        assert_eq!(nanos(30, 600, true), Some(50_000_000));
        assert_eq!(nanos(30, 0, true), None);
        assert_eq!(nanos(30, 600, false), None);
    }

    #[test]
    fn failures_carry_their_status() {
        assert_eq!(check("appel", 0), Ok(()));
        let failure = check("appel", -12908).unwrap_err();
        assert_eq!(failure.to_string(), "appel : statut -12908");
        assert!(matches!(MediaError::from(failure), MediaError::Codec(_)));
    }
}
