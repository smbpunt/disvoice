//! Petits outils Core Foundation, CoreMedia et VideoToolbox communs à
//! l'encodeur et au décodeur : statuts d'erreur, propriétés de session,
//! attributs des tampons NV12, conversions de temps.

use std::time::Duration;

use disvoice_client_core::media::{FrameSize, MediaError};
use objc2_core_foundation::{CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_core_media::{CMTime, CMTimeFlags};
use objc2_core_video::{
    kCVPixelBufferHeightKey, kCVPixelBufferIOSurfacePropertiesKey,
    kCVPixelBufferPixelFormatTypeKey, kCVPixelBufferWidthKey,
};
use objc2_video_toolbox::VTSessionSetProperty;

/// Échelle des temps passés à VideoToolbox : la microseconde.
const MICROS: i32 = 1_000_000;

/// Statuts de VideoToolbox qui disent « pas de codec H.264 ici » (machine
/// virtuelle sans encodeur, par exemple) : `kVTCouldNotFindVideoEncoderErr`,
/// `kVTCouldNotFindVideoDecoderErr`, `kVTVideoEncoderNotAvailableNowErr`,
/// `kVTVideoDecoderNotAvailableNowErr`.
#[cfg(test)]
pub(crate) const CODEC_MISSING: [i32; 4] = [-12908, -12906, -12915, -12913];

/// Échec d'un appel au système, avec son statut.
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

/// `Ok` si `status` vaut zéro.
pub(crate) fn check(call: &'static str, status: i32) -> Result<(), Failure> {
    if status == 0 {
        Ok(())
    } else {
        Err(Failure { call, status })
    }
}

/// Booléen Core Foundation (constantes du système, jamais libérées).
pub(crate) fn cf_bool(value: bool) -> &'static CFType {
    CFBoolean::new(value)
}

/// Règle une propriété d'une session VideoToolbox.
///
/// # Safety
///
/// `session` est une session VideoToolbox vivante (compression ou
/// décompression : la signature du système n'en dit pas plus que `CFType`),
/// `key` une de ses propriétés, et `value` un objet CF du type que `key`
/// attend (booléen, nombre, tableau, chaîne).
pub(crate) unsafe fn set_property(
    session: &CFType,
    key: &CFString,
    value: &CFType,
) -> Result<(), Failure> {
    // SAFETY: garanti par l'appelant, voir « Safety » ci-dessus.
    let status = unsafe { VTSessionSetProperty(session, key, Some(value)) };
    check("VTSessionSetProperty", status)
}

/// Attributs de tampons NV12 adossés à des IOSurface : formats acceptés
/// (`420v`, `420f`) et, pour un encodeur, la taille.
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
    // SAFETY: constantes `CFStringRef` exportées par CoreVideo, valides
    // pendant toute la vie du processus.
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
        // SAFETY: constantes `CFStringRef` exportées par CoreVideo.
        unsafe {
            keys.push(kCVPixelBufferWidthKey);
            keys.push(kCVPixelBufferHeightKey);
        }
        values.push(width);
        values.push(height);
    }
    CFDictionary::from_slices(&keys, &values)
}

/// Instant d'une image, en microsecondes, pour VideoToolbox.
pub(crate) fn cm_time(timestamp: Duration) -> CMTime {
    CMTime {
        value: i64::try_from(timestamp.as_micros()).unwrap_or(i64::MAX),
        timescale: MICROS,
        flags: CMTimeFlags::Valid,
        epoch: 0,
    }
}

/// Temps CoreMedia (valeur, échelle, valide ?) en nanosecondes ; `None`
/// pour un temps invalide ou une échelle nulle.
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
