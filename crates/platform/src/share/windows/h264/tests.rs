use super::*;

/// Écrivain de bits pour fabriquer des SPS et des en-têtes de tranche.
#[derive(Default)]
struct Writer {
    bytes: Vec<u8>,
    used: u32,
}

impl Writer {
    fn bit(&mut self, bit: u32) -> &mut Self {
        if self.used.is_multiple_of(8) {
            self.bytes.push(0);
        }
        if bit != 0 {
            let last = self.bytes.len() - 1;
            self.bytes[last] |= 0x80 >> (self.used % 8);
        }
        self.used += 1;
        self
    }

    fn bits(&mut self, value: u32, count: u32) -> &mut Self {
        for shift in (0..count).rev() {
            self.bit(value >> shift & 1);
        }
        self
    }

    fn ue(&mut self, value: u32) -> &mut Self {
        let coded = value + 1;
        let length = 32 - coded.leading_zeros();
        self.bits(0, length - 1).bits(coded, length)
    }

    /// Bit d'arrêt et remplissage.
    fn finish(&mut self) -> Vec<u8> {
        self.bit(1);
        while !self.used.is_multiple_of(8) {
            self.bit(0);
        }
        std::mem::take(&mut self.bytes)
    }
}

/// SPS Baseline de `width_mbs` × `height_mbs` macroblocs, recadré en bas
/// de `crop_bottom` unités (2 lignes chacune).
fn baseline_sps(constraints: u8, width_mbs: u32, height_mbs: u32, crop_bottom: u32) -> Vec<u8> {
    let mut writer = Writer::default();
    writer.ue(0); // seq_parameter_set_id
    writer.ue(0); // log2_max_frame_num_minus4
    writer.ue(2); // pic_order_cnt_type
    writer.ue(1); // max_num_ref_frames
    writer.bit(0); // gaps_in_frame_num_value_allowed_flag
    writer.ue(width_mbs - 1).ue(height_mbs - 1);
    writer.bit(1); // frame_mbs_only_flag
    writer.bit(1); // direct_8x8_inference_flag
    if crop_bottom > 0 {
        writer.bit(1).ue(0).ue(0).ue(0).ue(crop_bottom);
    } else {
        writer.bit(0);
    }
    writer.bit(0); // vui_parameters_present_flag
    let mut nal = vec![0x67, BASELINE, constraints, 0x28];
    nal.extend(writer.finish());
    nal
}

/// Tranche de type `slice_type` (0 P, 1 B, 2 I), IDR ou non.
fn slice(idr: bool, slice_type: u32) -> Vec<u8> {
    let mut writer = Writer::default();
    writer.ue(0).ue(slice_type).ue(0);
    let mut nal = vec![if idr { 0x65 } else { 0x41 }];
    nal.extend(writer.finish());
    nal.extend([0x88, 0x84, 0x21]);
    nal
}

fn annex_b(nals: &[&[u8]], long_codes: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for nal in nals {
        out.extend_from_slice(if long_codes {
            &[0, 0, 0, 1]
        } else {
            &[0, 0, 1]
        });
        out.extend_from_slice(nal);
    }
    out
}

fn kinds(data: &[u8]) -> Vec<NalKind> {
    nal_units(data)
        .into_iter()
        .filter_map(NalKind::of)
        .collect()
}

const PPS: [u8; 4] = [0x68, 0xce, 0x38, 0x80];

#[test]
fn nal_units_are_split_on_short_and_long_start_codes() {
    let data = [
        0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 1, 0x65, 4,
    ];
    let nals = nal_units(&data);
    assert_eq!(nals, vec![&[0x67, 1, 2][..], &[0x68, 3], &[0x65, 4]]);
    assert!(nal_units(&[1, 2, 3]).is_empty());
}

#[test]
fn an_idr_gets_the_last_parameter_sets_in_front() {
    let sps = baseline_sps(0xc0, 120, 68, 4);
    let mut params = ParameterSets::default();
    // SPS et PPS seulement dans l'en-tête de séquence du type de sortie.
    params.remember(&annex_b(&[&sps, &PPS], true));
    let aud = [0x09, 0xf0];
    let (data, kind) = access_unit(&annex_b(&[&aud, &slice(true, 7)], false), &mut params).unwrap();
    assert_eq!(kind, FrameKind::Key);
    assert_eq!(
        kinds(&data),
        vec![NalKind::Sps, NalKind::Pps, NalKind::IdrSlice]
    );
    assert!(data.starts_with(&[0, 0, 0, 1, 0x67, BASELINE, 0xe0]));
    // Une image ordinaire passe telle quelle, sans délimiteur.
    let (data, kind) =
        access_unit(&annex_b(&[&aud, &slice(false, 5)], false), &mut params).unwrap();
    assert_eq!(kind, FrameKind::Delta);
    assert_eq!(kinds(&data), vec![NalKind::Slice]);
}

#[test]
fn parameter_sets_in_band_are_not_duplicated() {
    let sps = baseline_sps(0x40, 40, 23, 0);
    let mut params = ParameterSets::default();
    let input = annex_b(&[&sps, &PPS, &slice(true, 2)], true);
    let (data, kind) = access_unit(&input, &mut params).unwrap();
    assert_eq!(kind, FrameKind::Key);
    assert_eq!(
        kinds(&data),
        vec![NalKind::Sps, NalKind::Pps, NalKind::IdrSlice]
    );
}

#[test]
fn b_slices_and_bare_keyframes_are_refused() {
    let mut params = ParameterSets::default();
    let idr = annex_b(&[&slice(true, 7)], true);
    assert_eq!(
        access_unit(&idr, &mut params),
        Err(StreamError::MissingParameterSets)
    );
    let b = annex_b(&[&slice(false, 6)], true);
    assert_eq!(access_unit(&b, &mut params), Err(StreamError::BSlice));
    assert_eq!(access_unit(&[], &mut params), Err(StreamError::NoNal));
    assert_eq!(
        access_unit(&[0, 0, 1, 0x41], &mut params),
        Err(StreamError::UnreadableSlice)
    );
}

#[test]
fn the_picture_size_comes_from_the_sps_with_cropping() {
    assert_eq!(
        picture_size(&baseline_sps(0xe0, 120, 68, 4)),
        Some((1920, 1080))
    );
    assert_eq!(
        picture_size(&baseline_sps(0xe0, 40, 23, 0)),
        Some((640, 368))
    );
    assert_eq!(
        picture_size(&baseline_sps(0xe0, 40, 23, 4)),
        Some((640, 360))
    );
    assert_eq!(picture_size(&[0x67, BASELINE]), None);
    // Recadrage plus grand que l'image.
    assert_eq!(picture_size(&baseline_sps(0xe0, 1, 1, 9)), None);
    let data = annex_b(&[&PPS, &baseline_sps(0, 2, 2, 0)], true);
    assert_eq!(first_sps(&data).and_then(picture_size), Some((32, 32)));
}

#[test]
fn escaped_bytes_are_removed_before_reading() {
    assert_eq!(sps::unescape(&[0, 0, 3, 1, 0, 0, 3]), vec![0, 0, 1, 0, 0]);
}

/// PPS d'identifiant `id`, suivi de l'octet `tail` pour les distinguer.
fn pps(id: u32, tail: u8) -> Vec<u8> {
    let mut nal = vec![0x68];
    nal.extend(Writer::default().ue(id).ue(0).finish());
    nal.push(tail);
    nal
}

#[test]
fn every_parameter_set_is_kept_once_per_identifier() {
    let mut params = ParameterSets::default();
    let sps = baseline_sps(0xc0, 40, 23, 0);
    // Deux PPS (identifiants 0 et 1), puis le PPS 0 remplacé.
    let (pps_0, pps_1, pps_0_bis) = (pps(0, 1), pps(1, 2), pps(0, 3));
    params.remember(&annex_b(&[&sps, &pps_0, &pps_1, &pps_0_bis], true));
    let (data, _) = access_unit(&annex_b(&[&slice(true, 7)], true), &mut params).unwrap();
    let nals = nal_units(&data);
    assert_eq!(nals.len(), 4, "SPS, deux PPS, IDR");
    assert_eq!(nals[1], &pps_1[..]);
    assert_eq!(nals[2], &pps_0_bis[..]);
    // Bornés en nombre et en taille.
    for id in 0..20 {
        params.remember(&annex_b(&[&pps(id, 4)], true));
    }
    let mut huge = pps(30, 5);
    huge.resize(MAX_SET_BYTES + 1, 7);
    params.remember(&annex_b(&[&huge], true));
    assert_eq!(params.pps.len(), MAX_SETS);
    assert!(params.pps.iter().all(|(id, _)| (12..20).contains(id)));
}

/// Générateur pseudo-aléatoire déterministe (congruence linéaire).
fn noise(seed: u64, length: usize) -> Vec<u8> {
    let mut state = seed;
    (0..length)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 56) as u8
        })
        .collect()
}

#[test]
fn malformed_streams_give_errors_without_panicking() {
    let sps = baseline_sps(0xc0, 120, 68, 4);
    let mut cases: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![0, 0, 1],
        vec![0, 0, 0, 1, 0x67],
        vec![0, 0, 1, 0x65],
        vec![0, 0, 1, 0x41, 0xff, 0xff, 0xff, 0xff],
        // Exp-Golomb démesurés : longs préfixes de zéros.
        vec![0, 0, 1, 0x67, 66, 0xe0, 0x28, 0, 0, 3, 0, 0, 3, 0, 1],
        vec![0, 0, 1, 0x67, 66, 0xe0, 0x28, 0x00, 0x00, 0x03, 0x00, 0x80],
        vec![0, 0, 1, 0x41, 0x00, 0x00, 0x03, 0x00, 0x00, 0x03, 0x01],
    ];
    for cut in 0..sps.len() {
        cases.push(annex_b(&[&sps[..cut], &pps(0, 1), &slice(true, 7)], true));
    }
    for seed in 0..300u64 {
        let mut data = noise(seed, (seed as usize * 7) % 200);
        if seed % 3 == 0 {
            data.splice(0..0, [0, 0, 0, 1, 0x67, 66]);
        }
        cases.push(data);
    }
    for data in &cases {
        for nal in nal_units(data) {
            let _ = picture_size(nal);
        }
        let mut params = ParameterSets::default();
        let _ = access_unit(data, &mut params);
        let _ = access_unit(data, &mut params);
    }
    let mut params = ParameterSets::default();
    assert_eq!(access_unit(&[], &mut params), Err(StreamError::NoNal));
    assert_eq!(picture_size(&[0x67]), None);
    assert_eq!(first_sps(&[0, 0, 1, 0x67]).and_then(picture_size), None);
}
