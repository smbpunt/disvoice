//! What a frame shows, read in its H.264 units without decoding anything
//! (F474): pure logic. Its sender vouches for nothing: what is unreadable is
//! told as such, and it is `limits` that judges.

use std::collections::HashMap;

use disvoice_protocol::h264::{NalKind, Pps, SliceStart, Sps, nal_units};

/// Size of a picture: shown, and coded, before cropping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct PictureSize {
    pub(crate) shown: (u32, u32),
    pub(crate) coded: (u32, u32),
}

impl PictureSize {
    /// Size that holds both.
    pub(crate) fn max(self, other: Self) -> Self {
        Self {
            shown: largest(self.shown, other.shown),
            coded: largest(self.coded, other.coded),
        }
    }
}

/// Smallest box that holds both.
pub(crate) fn largest(one: (u32, u32), other: (u32, u32)) -> (u32, u32) {
    (one.0.max(other.0), one.1.max(other.1))
}

/// Is a frame a key frame, and does it bring the size of its pictures?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameKind {
    /// No IDR slice.
    Delta,
    /// All its IDR slices refer to an SPS of the frame, placed before them and
    /// that reaches the viewers.
    KeyWithSize,
    /// One of them refers to something else: only what was received before
    /// can tell its size.
    KeyWithoutSize,
}

/// Content of a frame, for the relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Contents {
    pub(crate) kind: FrameKind,
    /// Pictures it holds, at least one: hidden in the same frame, several
    /// count as many.
    pub(crate) pictures: u32,
    /// Largest size its SPSs announce, if it has any.
    pub(crate) announced: Option<PictureSize>,
    /// One of its SPSs or PPSs, or the start of one of its slices, is
    /// unreadable, or it holds units that no honest client sends.
    pub(crate) unreadable: bool,
}

impl Contents {
    /// Reads a frame in Annex B.
    pub(crate) fn of(frame: &[u8]) -> Self {
        let mut reader = Reader::default();
        let units = nal_units(frame);
        reader.unreadable = units.len() > MAX_UNITS;
        for nal in units.into_iter().take(MAX_UNITS) {
            reader.read(nal);
        }
        Self {
            kind: reader.kind,
            pictures: reader.pictures.max(1),
            announced: reader.announced,
            unreadable: reader.unreadable,
        }
    }

    pub(crate) fn is_keyframe(&self) -> bool {
        match self.kind {
            FrameKind::Delta => false,
            FrameKind::KeyWithSize | FrameKind::KeyWithoutSize => true,
        }
    }
}

/// Units of a frame at most: a picture has a few slices, no more.
const MAX_UNITS: usize = 64;

/// Bytes of an SPS and of its PPS at most to be sure that they leave together:
/// str0m drops both if they do not fit in one packet.
const MAX_PARAMETER_BYTES: usize = 1000;

/// Units of a frame read so far.
struct Reader {
    kind: FrameKind,
    pictures: u32,
    announced: Option<PictureSize>,
    unreadable: bool,
    /// Last SPS and last PPS that did not leave yet, and their length: str0m
    /// sends them together in front of the unit that follows, and the ones
    /// before them never.
    waiting_sps: Option<(u32, usize)>,
    waiting_pps: Option<(Pps, usize)>,
    /// Identifiers of the SPSs of the frame that left, one bit each.
    sps: u32,
    /// Its PPSs that left: identifier → that of their SPS.
    pps: HashMap<u32, u32>,
    /// Last slice, as long as nothing says that its picture is over.
    last: Option<LastSlice>,
}

/// What tells whether the next slice belongs to the same picture.
#[derive(Clone, Copy)]
struct LastSlice {
    kind: NalKind,
    start: SliceStart,
    /// Its picture serves as a reference to others.
    reference: bool,
}

impl LastSlice {
    /// The slices of a picture follow in order, of the same kind and the same
    /// PPS, all reference or none (H.264, 7.4.1.2.4).
    fn continues_with(self, next: Self) -> bool {
        (self.kind, self.reference) == (next.kind, next.reference)
            && self.start.pps == next.start.pps
            && self.start.first_macroblock < next.start.first_macroblock
    }
}

impl Default for Reader {
    fn default() -> Self {
        Self {
            kind: FrameKind::Delta,
            pictures: 0,
            announced: None,
            unreadable: false,
            waiting_sps: None,
            waiting_pps: None,
            sps: 0,
            pps: HashMap::new(),
            last: None,
        }
    }
}

impl Reader {
    fn read(&mut self, nal: &[u8]) {
        match NalKind::of(nal) {
            Some(kind @ (NalKind::Slice | NalKind::IdrSlice)) => {
                self.send_parameters();
                self.slice(kind, nal);
            }
            Some(NalKind::Sps) => {
                self.last = None;
                self.sps(nal);
            }
            Some(NalKind::Pps) => {
                self.last = None;
                match Pps::read(nal) {
                    Some(pps) => self.waiting_pps = Some((pps, nal.len())),
                    None => self.unreadable = true,
                }
            }
            Some(NalKind::AccessUnitDelimiter) => self.last = None,
            Some(NalKind::Ancillary) => self.send_parameters(),
            // A network packet hidden there would be unpacked by the viewers.
            Some(NalKind::Other) | None => self.unreadable = true,
        }
    }

    /// The SPS and the PPS that wait leave, if both are there.
    fn send_parameters(&mut self) {
        let (Some((sps, sps_bytes)), Some((pps, pps_bytes))) = (self.waiting_sps, self.waiting_pps)
        else {
            return;
        };
        (self.waiting_sps, self.waiting_pps) = (None, None);
        if sps_bytes + pps_bytes <= MAX_PARAMETER_BYTES {
            self.sps |= 1 << sps;
            self.pps.insert(pps.id, pps.sps);
        }
    }

    fn sps(&mut self, nal: &[u8]) {
        let Some(sps) = Sps::read(nal) else {
            self.unreadable = true;
            return;
        };
        let size = PictureSize {
            shown: sps.shown,
            coded: sps.coded,
        };
        self.announced = Some(self.announced.map_or(size, |known| known.max(size)));
        self.waiting_sps = Some((sps.id, nal.len()));
    }

    fn slice(&mut self, kind: NalKind, nal: &[u8]) {
        let Some(slice) = SliceStart::read(nal) else {
            self.unreadable = true;
            return;
        };
        let new = LastSlice {
            kind,
            start: slice,
            reference: nal.first().is_some_and(|header| header & 0x60 != 0),
        };
        let follows = self.last.is_some_and(|last| last.continues_with(new));
        self.pictures = self.pictures.saturating_add(u32::from(!follows));
        self.last = Some(new);
        if kind == NalKind::IdrSlice {
            let sps = self.pps.get(&slice.pps);
            let sized = sps.is_some_and(|sps| self.sps >> sps & 1 == 1);
            self.kind = match self.kind {
                FrameKind::Delta | FrameKind::KeyWithSize if sized => FrameKind::KeyWithSize,
                FrameKind::Delta | FrameKind::KeyWithSize | FrameKind::KeyWithoutSize => {
                    FrameKind::KeyWithoutSize
                }
            };
        }
    }
}

#[cfg(test)]
mod tests;
