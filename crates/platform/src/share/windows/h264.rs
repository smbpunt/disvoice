//! H.264 stream returned by Media Foundation, reshaped for the network
//! (pure functions): Annex B NALs, SPS and PPS before each IDR
//! frame, no B slices, Constrained Baseline profile (`42e0xx`).
//!
//! The Media Foundation encoder outputs Annex B, but does not promise to
//! repeat SPS and PPS before each IDR (they may only be in
//! the `MF_MT_MPEG_SEQUENCE_HEADER` attribute of the output type): all those
//! seen are kept, one per identifier ([`ParameterSets`]), and put back in front of
//! each IDR.

mod sps;

#[cfg(test)]
mod tests;

use disvoice_client_core::media::FrameKind;

pub(super) use sps::picture_size;

/// Start code written in front of each NAL.
const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// `profile_idc` of the Baseline profile.
const BASELINE: u8 = 66;

/// `constraint_set0..2` flags: Constrained Baseline, as announced
/// in the SDP (`42e01f`).
const CONSTRAINED_FLAGS: u8 = 0xe0;

/// NAL types useful here (H.264, table 7-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NalKind {
    /// Slice of an ordinary frame.
    Slice,
    /// Slice of an IDR frame.
    IdrSlice,
    /// Sequence parameter set.
    Sps,
    /// Picture parameter set.
    Pps,
    /// Access unit delimiter, useless on the network.
    AccessUnitDelimiter,
    /// Any other type (SEI…), passed on as is.
    Other,
}

impl NalKind {
    /// Type of a NAL from its first byte.
    pub(super) fn of(nal: &[u8]) -> Option<Self> {
        Some(match nal.first()? & 0x1f {
            1 => Self::Slice,
            5 => Self::IdrSlice,
            7 => Self::Sps,
            8 => Self::Pps,
            9 => Self::AccessUnitDelimiter,
            _ => Self::Other,
        })
    }
}

/// Refused stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum StreamError {
    /// No NAL in the returned bytes.
    #[error("image encodée sans NAL Annex B")]
    NoNal,
    /// A B slice: forbidden by the negotiated profile.
    #[error("image B rendue par l'encodeur")]
    BSlice,
    /// Unreadable slice header.
    #[error("en-tête de tranche illisible")]
    UnreadableSlice,
    /// An IDR with no known SPS or PPS: a viewer could not
    /// decode it.
    #[error("image clé sans SPS ni PPS")]
    MissingParameterSets,
}

/// Parameter sets kept per kind (SPS or PPS): beyond that, the oldest
/// is forgotten.
const MAX_SETS: usize = 8;

/// Maximum size of a retained parameter set; a larger one is
/// ignored (a Baseline SPS is a few dozen bytes).
const MAX_SET_BYTES: usize = 512;

/// SPS and PPS seen (without start code), one per identifier, the last
/// received winning; bounded in number ([`MAX_SETS`]) and in size.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ParameterSets {
    sps: Vec<(u32, Vec<u8>)>,
    pps: Vec<(u32, Vec<u8>)>,
}

impl ParameterSets {
    /// Retains the SPS and PPS of an Annex B block (stream or sequence
    /// header of the output type).
    pub(super) fn remember(&mut self, annex_b: &[u8]) {
        for nal in nal_units(annex_b) {
            if nal.len() > MAX_SET_BYTES {
                continue;
            }
            match NalKind::of(nal) {
                Some(NalKind::Sps) => {
                    if let Some(id) = first_ue(nal.get(4..)) {
                        keep(&mut self.sps, id, constrained(nal));
                    }
                }
                Some(NalKind::Pps) => {
                    if let Some(id) = first_ue(nal.get(1..)) {
                        keep(&mut self.pps, id, nal.to_vec());
                    }
                }
                _ => {}
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.sps.is_empty() || self.pps.is_empty()
    }

    /// All the SPS then all the PPS, in the order they were received.
    fn all(&self) -> impl Iterator<Item = &[u8]> {
        self.sps
            .iter()
            .chain(&self.pps)
            .map(|(_, nal)| nal.as_slice())
    }
}

/// First `ue(v)` integer of a payload (identifier of an SPS after
/// its three profile and level bytes, or of a PPS).
fn first_ue(payload: Option<&[u8]>) -> Option<u32> {
    let payload = sps::unescape(payload?);
    sps::Bits::new(&payload).ue()
}

/// Stores `nal` under `id`: replaces the one with the same identifier, otherwise
/// adds it, forgetting the oldest beyond [`MAX_SETS`].
fn keep(sets: &mut Vec<(u32, Vec<u8>)>, id: u32, nal: Vec<u8>) {
    sets.retain(|(known, _)| *known != id);
    if sets.len() >= MAX_SETS {
        sets.remove(0);
    }
    sets.push((id, nal));
}

/// NALs of an Annex B block (start codes `00 00 01` or `00 00 00 01`),
/// without their start code or the zeros that precede it.
pub(super) fn nal_units(data: &[u8]) -> Vec<&[u8]> {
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
        let mut end = starts.get(position + 1).map_or(data.len(), |next| next - 3);
        while end > start && data[end - 1] == 0 {
            end -= 1;
        }
        if end > start {
            nals.push(&data[start..end]);
        }
    }
    nals
}

/// Copy of an SPS, announced as Constrained Baseline if it is Baseline. The
/// first three bytes never carry an escape byte
/// (`profile_idc` is 66, non-zero).
fn constrained(sps: &[u8]) -> Vec<u8> {
    let mut sps = sps.to_vec();
    if sps.len() >= 4 && sps[1] == BASELINE {
        sps[2] |= CONSTRAINED_FLAGS;
    }
    sps
}

/// Slice header bytes read: `first_mb_in_slice` and `slice_type`
/// fit comfortably in them.
const SLICE_HEADER_BYTES: usize = 16;

/// Is a slice B? Reads `first_mb_in_slice` then `slice_type`.
fn is_b_slice(nal: &[u8]) -> Result<bool, StreamError> {
    let header = nal.get(1..).unwrap_or_default();
    let payload = sps::unescape(&header[..header.len().min(SLICE_HEADER_BYTES)]);
    let mut bits = sps::Bits::new(&payload);
    let slice_type = bits
        .ue()
        .and_then(|_first_mb| bits.ue())
        .ok_or(StreamError::UnreadableSlice)?;
    Ok(slice_type % 5 == 1)
}

/// Reshapes a frame returned by the encoder: NALs in Annex B with 4-byte
/// start codes, delimiters removed, SPS and PPS (the last
/// known) at the head of each IDR. Also returns the nature of the frame: key if
/// and only if it carries an IDR slice.
pub(super) fn access_unit(
    data: &[u8],
    params: &mut ParameterSets,
) -> Result<(Vec<u8>, FrameKind), StreamError> {
    let nals = nal_units(data);
    if nals.is_empty() {
        return Err(StreamError::NoNal);
    }
    params.remember(data);
    let mut idr = false;
    for nal in &nals {
        match NalKind::of(nal) {
            Some(NalKind::IdrSlice) => idr = true,
            Some(NalKind::Slice) if is_b_slice(nal)? => return Err(StreamError::BSlice),
            _ => {}
        }
    }
    let mut out = Vec::with_capacity(data.len() + 64);
    let mut push = |nal: &[u8]| {
        out.extend_from_slice(&START_CODE);
        out.extend_from_slice(nal);
    };
    if idr {
        if params.is_empty() {
            return Err(StreamError::MissingParameterSets);
        }
        params.all().for_each(&mut push);
    }
    for nal in nals {
        match NalKind::of(nal) {
            Some(NalKind::AccessUnitDelimiter) => {}
            // Already written at the head of the IDR (retained version).
            Some(NalKind::Sps | NalKind::Pps) if idr => {}
            Some(NalKind::Sps) => push(&constrained(nal)),
            _ => push(nal),
        }
    }
    let kind = if idr {
        FrameKind::Key
    } else {
        FrameKind::Delta
    };
    Ok((out, kind))
}

/// First SPS of an Annex B block, to read the frame size
/// ([`picture_size`]).
pub(super) fn first_sps(data: &[u8]) -> Option<&[u8]> {
    nal_units(data)
        .into_iter()
        .find(|nal| NalKind::of(nal) == Some(NalKind::Sps))
}
