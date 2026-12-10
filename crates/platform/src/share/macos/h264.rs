//! Pure H.264 conversions between VideoToolbox's format (AVCC: each
//! NAL preceded by its 4-byte length, parameter sets separate in
//! the format description) and the network's (Annex B: NALs separated by
//! start codes, SPS and PPS at the head of each keyframe).

use disvoice_client_core::media::MediaError;

/// Start code written in front of each NAL.
const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// Length of a NAL's AVCC header (VideoToolbox writes 4 bytes).
pub(crate) const AVCC_LENGTH_BYTES: usize = 4;

/// NAL types useful here.
pub(crate) const NAL_IDR: u8 = 5;
pub(crate) const NAL_SPS: u8 = 7;
pub(crate) const NAL_PPS: u8 = 8;
const NAL_AUD: u8 = 9;

/// Type of a NAL (5 low-order bits of the first byte).
pub(crate) fn nal_type(nal: &[u8]) -> Option<u8> {
    nal.first().map(|header| header & 0x1f)
}

/// NALs of an AVCC buffer; error if a length overflows or is zero.
pub(crate) fn avcc_nals(avcc: &[u8]) -> Result<Vec<&[u8]>, MediaError> {
    let mut nals = Vec::new();
    let mut rest = avcc;
    while !rest.is_empty() {
        let (header, body) = rest
            .split_first_chunk::<AVCC_LENGTH_BYTES>()
            .ok_or(MediaError::InvalidFrame("en-tête AVCC tronqué"))?;
        let len = u32::from_be_bytes(*header) as usize;
        if len == 0 || len > body.len() {
            return Err(MediaError::InvalidFrame("longueur AVCC invalide"));
        }
        let (nal, next) = body.split_at(len);
        nals.push(nal);
        rest = next;
    }
    Ok(nals)
}

/// AVCC frame → Annex B. If it contains an IDR slice, the parameter
/// sets (`parameter_sets()`, SPS then PPS) are written in front; they are
/// read only in that case. Returns true for a keyframe.
pub(crate) fn avcc_to_annex_b<'a>(
    avcc: &[u8],
    parameter_sets: impl FnOnce() -> Result<Vec<&'a [u8]>, MediaError>,
    out: &mut Vec<u8>,
) -> Result<bool, MediaError> {
    let nals = avcc_nals(avcc)?;
    let keyframe = nals.iter().any(|nal| nal_type(nal) == Some(NAL_IDR));
    out.clear();
    if keyframe {
        for set in parameter_sets()? {
            out.extend_from_slice(&START_CODE);
            out.extend_from_slice(set);
        }
    }
    for nal in nals {
        out.extend_from_slice(&START_CODE);
        out.extend_from_slice(nal);
    }
    Ok(keyframe)
}

/// NALs of an Annex B stream (3- or 4-byte start codes), without the zeros
/// preceding the next code. What precedes the first code is ignored.
pub(crate) fn annex_b_nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut index = 0;
    while index + 3 <= data.len() {
        if data[index..index + 3] == [0, 0, 1] {
            starts.push(index + 3);
            index += 3;
        } else {
            index += 1;
        }
    }
    let mut nals = Vec::with_capacity(starts.len());
    for (position, &start) in starts.iter().enumerate() {
        let end = starts.get(position + 1).map_or(data.len(), |next| next - 3);
        let mut nal = &data[start..end.max(start)];
        while let [rest @ .., 0] = nal {
            nal = rest;
        }
        if !nal.is_empty() {
            nals.push(nal);
        }
    }
    nals
}

/// Annex B frame prepared for VideoToolbox.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct AccessUnit<'a> {
    /// Last SPS of the frame, if there is one.
    pub(crate) sps: Option<&'a [u8]>,
    /// Last PPS of the frame, if there is one.
    pub(crate) pps: Option<&'a [u8]>,
    /// The other NALs (without picture delimiter), in AVCC format.
    pub(crate) avcc: Vec<u8>,
}

/// Annex B frame → separate parameter sets and NALs in AVCC format.
pub(crate) fn annex_b_to_avcc(data: &[u8]) -> Result<AccessUnit<'_>, MediaError> {
    let mut unit = AccessUnit::default();
    for nal in annex_b_nals(data) {
        match nal_type(nal) {
            Some(NAL_SPS) => unit.sps = Some(nal),
            Some(NAL_PPS) => unit.pps = Some(nal),
            Some(NAL_AUD) => {}
            _ => {
                let len = u32::try_from(nal.len())
                    .map_err(|_| MediaError::InvalidFrame("NAL trop longue"))?;
                unit.avcc.extend_from_slice(&len.to_be_bytes());
                unit.avcc.extend_from_slice(nal);
            }
        }
    }
    Ok(unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPS: &[u8] = &[0x67, 0x42, 0xe0, 0x1f];
    const PPS: &[u8] = &[0x68, 0xce, 0x3c, 0x80];
    const IDR: &[u8] = &[0x65, 0x88, 0x84, 0x00, 0x00, 0x03, 0x01];
    const SLICE: &[u8] = &[0x41, 0x9a, 0x21];

    fn avcc(nals: &[&[u8]]) -> Vec<u8> {
        let mut out = Vec::new();
        for nal in nals {
            out.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            out.extend_from_slice(nal);
        }
        out
    }

    #[test]
    fn a_keyframe_gets_its_parameter_sets_in_front() {
        let mut out = Vec::new();
        let key = avcc_to_annex_b(&avcc(&[IDR]), || Ok(vec![SPS, PPS]), &mut out).unwrap();
        assert!(key);
        let expected = [&[0, 0, 0, 1], SPS, &[0, 0, 0, 1], PPS, &[0, 0, 0, 1], IDR].concat();
        assert_eq!(out, expected);
        assert_eq!(annex_b_nals(&out), vec![SPS, PPS, IDR]);
    }

    #[test]
    fn a_delta_frame_has_no_parameter_sets() {
        let mut out = vec![9, 9];
        let key = avcc_to_annex_b(
            &avcc(&[SLICE, SLICE]),
            || panic!("parameter sets read for an ordinary frame"),
            &mut out,
        )
        .unwrap();
        assert!(!key);
        assert_eq!(out, [&[0, 0, 0, 1], SLICE, &[0, 0, 0, 1], SLICE].concat());
    }

    #[test]
    fn broken_avcc_is_refused() {
        let mut out = Vec::new();
        let mut truncated = avcc(&[IDR]);
        truncated.pop();
        assert!(avcc_to_annex_b(&truncated, || Ok(vec![]), &mut out).is_err());
        assert!(avcc_nals(&[0, 0, 0]).is_err());
        assert!(avcc_nals(&[0, 0, 0, 0, 1]).is_err());
        assert_eq!(avcc_nals(&[]).unwrap(), Vec::<&[u8]>::new());
    }

    #[test]
    fn annex_b_accepts_short_start_codes_and_trailing_zeros() {
        let stream = [
            &[0, 0, 1],
            SPS,
            &[0, 0, 0, 1],
            PPS,
            &[0, 0, 1, 0x09, 0xf0, 0, 0, 1],
            IDR,
            &[0, 0],
        ]
        .concat();
        let unit = annex_b_to_avcc(&stream).unwrap();
        assert_eq!(unit.sps, Some(SPS));
        assert_eq!(unit.pps, Some(PPS));
        // The delimiter (9) is removed, the IDR keeps its escape byte.
        assert_eq!(unit.avcc, avcc(&[IDR]));
        assert_eq!(annex_b_nals(&[1, 2, 3]), Vec::<&[u8]>::new());
    }

    #[test]
    fn avcc_and_annex_b_round_trip() {
        let original = avcc(&[IDR, SLICE]);
        let mut annex_b = Vec::new();
        avcc_to_annex_b(&original, || Ok(vec![SPS, PPS]), &mut annex_b).unwrap();
        let unit = annex_b_to_avcc(&annex_b).unwrap();
        assert_eq!((unit.sps, unit.pps), (Some(SPS), Some(PPS)));
        assert_eq!(unit.avcc, original);
    }
}
