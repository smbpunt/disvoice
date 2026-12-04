//! Analyse d'un flux H.264 « Annex B » (ce que rend Media Foundation) pour
//! les exemples T21 (jetable) : types de NAL et de tranche, pour prouver
//! l'absence d'images B (même lecteur de bits que `macos_shared/vt.rs`).

#![allow(dead_code)]

/// Tranches vues, par type.
#[derive(Clone, Copy, Debug, Default)]
pub struct SliceCounts {
    pub i: u32,
    pub p: u32,
    pub b: u32,
    /// SP / SI (jamais attendues).
    pub other: u32,
    /// En-tête de tranche illisible.
    pub unparsed: u32,
    /// Images encodées où aucune tranche n'a été trouvée (flux pas en
    /// Annex B, ou NAL d'un autre type seulement).
    pub frames_without_slice: u32,
}

/// Absence d'images B : prouvée seulement si chaque image encodée a été lue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BFrames {
    /// Au moins une tranche B vue.
    Present,
    /// Aucune tranche B, et le flux a été lu en entier : I + P ≥ images
    /// encodées, aucune tranche illisible, aucune image sans tranche.
    Absent,
    /// Aucune tranche B vue, mais le flux n'a pas été lu en entier : rien
    /// n'est prouvé (un « B : 0 » d'un flux illisible ne vaut rien).
    NotProven,
}

impl SliceCounts {
    pub fn add(&mut self, other: &SliceCounts) {
        self.i += other.i;
        self.p += other.p;
        self.b += other.b;
        self.other += other.other;
        self.unparsed += other.unparsed;
        self.frames_without_slice += other.frames_without_slice;
    }

    /// Verdict sur les images B pour `encoded` images encodées.
    pub fn b_frames(&self, encoded: u64) -> BFrames {
        if self.b > 0 {
            BFrames::Present
        } else if encoded > 0
            && self.unparsed == 0
            && self.frames_without_slice == 0
            && u64::from(self.i) + u64::from(self.p) >= encoded
        {
            BFrames::Absent
        } else {
            BFrames::NotProven
        }
    }

    /// Ligne de récapitulatif (console).
    pub fn text(&self, encoded: u64) -> String {
        let verdict = match self.b_frames(encoded) {
            BFrames::Present => "IMAGES B PRÉSENTES".to_string(),
            BFrames::Absent => "sans images B (prouvé : chaque image encodée a été lue)".into(),
            BFrames::NotProven => format!(
                "sans images B NON PROUVÉ (I + P = {} pour {encoded} images encodées, {} illisibles, {} images sans tranche)",
                u64::from(self.i) + u64::from(self.p),
                self.unparsed,
                self.frames_without_slice
            ),
        };
        format!(
            "tranches : I {}, P {}, B {}, autres {}, illisibles {}, images sans tranche {} — {verdict}",
            self.i, self.p, self.b, self.other, self.unparsed, self.frames_without_slice
        )
    }

    /// Objet JSON (`b_frames` : `"absent"`, `"present"` ou `"not_proven"`).
    pub fn json(&self, encoded: u64) -> String {
        let verdict = match self.b_frames(encoded) {
            BFrames::Present => "present",
            BFrames::Absent => "absent",
            BFrames::NotProven => "not_proven",
        };
        format!(
            "{{\"i\":{},\"p\":{},\"b\":{},\"other\":{},\"unparsed\":{},\"frames_without_slice\":{},\"b_frames\":\"{verdict}\"}}",
            self.i, self.p, self.b, self.other, self.unparsed, self.frames_without_slice
        )
    }
}

/// NAL d'un flux Annex B (séparées par `00 00 01` ou `00 00 00 01`).
pub fn annexb_nals(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut nals = Vec::with_capacity(starts.len());
    for (k, &start) in starts.iter().enumerate() {
        let mut end = starts.get(k + 1).map_or(data.len(), |&next| next - 3);
        // Zéros de fin (préfixe sur 4 octets de la NAL suivante).
        while end > start && data[end - 1] == 0 {
            end -= 1;
        }
        if end > start {
            nals.push(&data[start..end]);
        }
    }
    nals
}

/// Lecteur de bits d'un en-tête de tranche, octets d'échappement
/// (`00 00 03`) retirés.
struct Bits {
    bytes: Vec<u8>,
    pos: usize,
}

impl Bits {
    fn new(payload: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(32);
        let mut zeros = 0;
        for &b in payload.iter().take(32) {
            if zeros >= 2 && b == 3 {
                zeros = 0;
                continue;
            }
            zeros = if b == 0 { zeros + 1 } else { 0 };
            bytes.push(b);
        }
        Self { bytes, pos: 0 }
    }

    fn bit(&mut self) -> Option<u32> {
        let byte = *self.bytes.get(self.pos / 8)?;
        let bit = (byte >> (7 - self.pos % 8)) & 1;
        self.pos += 1;
        Some(u32::from(bit))
    }

    /// Exp-Golomb non signé.
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        let mut value = 0u32;
        for _ in 0..zeros {
            value = (value << 1) | self.bit()?;
        }
        Some((1u32 << zeros) - 1 + value)
    }
}

/// Image IDR présente, SPS présent, et types des tranches. `data` est une
/// image encodée : si aucune tranche n'y est trouvée, elle est comptée dans
/// `frames_without_slice`.
pub fn analyse(data: &[u8]) -> (bool, bool, SliceCounts) {
    let mut counts = SliceCounts::default();
    let mut idr = false;
    let mut sps = false;
    for nal in annexb_nals(data) {
        let Some(&header) = nal.first() else { continue };
        let kind = header & 0x1f;
        match kind {
            5 => idr = true,
            7 => sps = true,
            _ => {}
        }
        if kind != 1 && kind != 5 {
            continue;
        }
        let mut bits = Bits::new(&nal[1..]);
        let slice_type = bits.ue().and_then(|_first_mb| bits.ue());
        match slice_type.map(|t| t % 5) {
            Some(0) => counts.p += 1,
            Some(1) => counts.b += 1,
            Some(2) => counts.i += 1,
            Some(_) => counts.other += 1,
            None => counts.unparsed += 1,
        }
    }
    if counts.i + counts.p + counts.b + counts.other + counts.unparsed == 0 {
        counts.frames_without_slice = 1;
    }
    (idr, sps, counts)
}
