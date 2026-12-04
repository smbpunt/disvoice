//! Flux H.264 rendu par Media Foundation, remis en forme pour le réseau
//! (fonctions pures) : NAL au format Annex B, SPS et PPS avant chaque image
//! IDR, aucune tranche B, profil Constrained Baseline (`42e0xx`).
//!
//! L'encodeur de Media Foundation sort de l'Annex B, mais ne promet pas de
//! répéter SPS et PPS devant chaque IDR (ils peuvent n'être que dans
//! l'attribut `MF_MT_MPEG_SEQUENCE_HEADER` du type de sortie) : tous ceux
//! vus sont gardés, un par identifiant ([`ParameterSets`]), et remis devant
//! chaque IDR.

mod sps;

#[cfg(test)]
mod tests;

use disvoice_client_core::media::FrameKind;

pub(super) use sps::picture_size;

/// Code de début écrit devant chaque NAL.
const START_CODE: [u8; 4] = [0, 0, 0, 1];

/// `profile_idc` du profil Baseline.
const BASELINE: u8 = 66;

/// Drapeaux `constraint_set0..2` : Constrained Baseline, comme annoncé
/// dans le SDP (`42e01f`).
const CONSTRAINED_FLAGS: u8 = 0xe0;

/// Types de NAL utiles ici (H.264, table 7-1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum NalKind {
    /// Tranche d'une image ordinaire.
    Slice,
    /// Tranche d'une image IDR.
    IdrSlice,
    /// Jeu de paramètres de séquence.
    Sps,
    /// Jeu de paramètres d'image.
    Pps,
    /// Délimiteur d'unité d'accès, inutile sur le réseau.
    AccessUnitDelimiter,
    /// Tout autre type (SEI…), transmis tel quel.
    Other,
}

impl NalKind {
    /// Type d'une NAL d'après son premier octet.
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

/// Flux refusé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(super) enum StreamError {
    /// Aucune NAL dans les octets rendus.
    #[error("image encodée sans NAL Annex B")]
    NoNal,
    /// Une tranche B : interdite par le profil négocié.
    #[error("image B rendue par l'encodeur")]
    BSlice,
    /// En-tête de tranche illisible.
    #[error("en-tête de tranche illisible")]
    UnreadableSlice,
    /// Une IDR sans SPS ni PPS connus : un spectateur ne pourrait pas la
    /// décoder.
    #[error("image clé sans SPS ni PPS")]
    MissingParameterSets,
}

/// Jeux de paramètres retenus par sorte (SPS ou PPS) : au-delà, le plus
/// ancien est oublié.
const MAX_SETS: usize = 8;

/// Taille maximale d'un jeu de paramètres retenu ; un plus grand est
/// ignoré (un SPS Baseline fait quelques dizaines d'octets).
const MAX_SET_BYTES: usize = 512;

/// SPS et PPS vus (sans code de début), un par identifiant, le dernier
/// reçu l'emportant ; bornés en nombre ([`MAX_SETS`]) et en taille.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ParameterSets {
    sps: Vec<(u32, Vec<u8>)>,
    pps: Vec<(u32, Vec<u8>)>,
}

impl ParameterSets {
    /// Retient les SPS et PPS d'un bloc Annex B (flux ou en-tête de
    /// séquence du type de sortie).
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

    /// Tous les SPS puis tous les PPS, dans l'ordre où ils ont été reçus.
    fn all(&self) -> impl Iterator<Item = &[u8]> {
        self.sps
            .iter()
            .chain(&self.pps)
            .map(|(_, nal)| nal.as_slice())
    }
}

/// Premier entier `ue(v)` d'une charge utile (identifiant d'un SPS après
/// ses trois octets de profil et de niveau, ou d'un PPS).
fn first_ue(payload: Option<&[u8]>) -> Option<u32> {
    let payload = sps::unescape(payload?);
    sps::Bits::new(&payload).ue()
}

/// Range `nal` sous `id` : remplace celui de même identifiant, sinon
/// l'ajoute en oubliant le plus ancien au-delà de [`MAX_SETS`].
fn keep(sets: &mut Vec<(u32, Vec<u8>)>, id: u32, nal: Vec<u8>) {
    sets.retain(|(known, _)| *known != id);
    if sets.len() >= MAX_SETS {
        sets.remove(0);
    }
    sets.push((id, nal));
}

/// NAL d'un bloc Annex B (codes de début `00 00 01` ou `00 00 00 01`),
/// sans leur code de début ni les zéros qui le précèdent.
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

/// Copie d'un SPS, annoncé Constrained Baseline s'il est Baseline. Les
/// trois premiers octets ne portent jamais d'octet d'échappement
/// (`profile_idc` vaut 66, non nul).
fn constrained(sps: &[u8]) -> Vec<u8> {
    let mut sps = sps.to_vec();
    if sps.len() >= 4 && sps[1] == BASELINE {
        sps[2] |= CONSTRAINED_FLAGS;
    }
    sps
}

/// Octets d'en-tête de tranche lus : `first_mb_in_slice` et `slice_type`
/// tiennent largement dedans.
const SLICE_HEADER_BYTES: usize = 16;

/// Une tranche est-elle B ? Lit `first_mb_in_slice` puis `slice_type`.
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

/// Remet en forme une image rendue par l'encodeur : NAL en Annex B à codes
/// de début de 4 octets, délimiteurs retirés, SPS et PPS (les derniers
/// connus) en tête de chaque IDR. Rend aussi la nature de l'image : clé si
/// et seulement si elle porte une tranche IDR.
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
            // Déjà écrits en tête de l'IDR (version retenue).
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

/// Premier SPS d'un bloc Annex B, pour lire la taille de l'image
/// ([`picture_size`]).
pub(super) fn first_sps(data: &[u8]) -> Option<&[u8]> {
    nal_units(data)
        .into_iter()
        .find(|nal| NalKind::of(nal) == Some(NalKind::Sps))
}
