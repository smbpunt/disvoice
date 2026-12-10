//! Recovery after an error: malformed inputs on the decoder, VideoToolbox
//! session put out of use under the encoder and the decoder.

use super::*;

/// Reproducible pseudo-random bytes.
fn random_bytes(len: usize, seed: u32) -> Vec<u8> {
    let mut state = seed | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 24) as u8
        })
        .collect()
}

/// Malformed Annex B packets drawn from a valid keyframe.
fn malformed(keyframe: &[u8], delta: &[u8]) -> Vec<(&'static str, Vec<u8>)> {
    let nals = h264::annex_b_nals(keyframe);
    let annex_b = |nals: &[&[u8]]| {
        nals.iter()
            .flat_map(|nal| [&[0, 0, 0, 1][..], nal].concat())
            .collect::<Vec<u8>>()
    };
    let one_byte_sps = {
        let mut changed: Vec<&[u8]> = nals.clone();
        changed[0] = &nals[0][..1];
        annex_b(&changed)
    };
    let mut cases = vec![
        ("random bytes", random_bytes(4_000, 7)),
        ("random after a start code", {
            let mut data = vec![0, 0, 0, 1, 0x65];
            data.extend(random_bytes(4_000, 11));
            data
        }),
        (
            "truncated keyframe",
            keyframe[..keyframe.len() / 2].to_vec(),
        ),
        ("truncated slice", delta[..delta.len().min(12)].to_vec()),
        ("SPS d'un octet", one_byte_sps),
        ("vide", Vec::new()),
    ];
    for seed in 1..20 {
        cases.push(("random", random_bytes(64 * seed as usize, seed)));
    }
    cases
}

#[test]
fn malformed_input_is_refused_and_the_next_keyframe_decodes() {
    let size = FrameSize::new(320, 180).unwrap();
    if !video_toolbox_or_skip(size) {
        return;
    }
    let mut encoder = VtEncoder::new();
    let keyframe = encode(&mut encoder, &pattern(size, 0), FrameKind::Key);
    let delta = encode(&mut encoder, &pattern(size, 1), FrameKind::Delta);
    assert!(keyframe.is_keyframe() && !delta.is_keyframe());
    let mut decoder = VtDecoder::new();
    for (index, (label, data)) in malformed(keyframe.data(), delta.data())
        .into_iter()
        .enumerate()
    {
        // Whatever the error or the absence of a frame: no panic, and
        // the next keyframe gets the decoder going again.
        let outcome = decoder.decode(&data);
        assert!(
            !matches!(outcome, Ok(Some(_))),
            "{label}: frame returned for malformed data"
        );
        let sent = pattern(size, 10 + index as u32);
        let key = encode(&mut encoder, &sent, FrameKind::Key);
        let decoded = decoder.decode(key.data()).unwrap();
        assert_close(&sent, &decoded.expect("decoded frame"), label);
    }
}

#[test]
fn a_broken_encoder_session_is_reopened_on_a_keyframe() {
    let size = FrameSize::new(320, 180).unwrap();
    if !video_toolbox_or_skip(size) {
        return;
    }
    let mut encoder = VtEncoder::new();
    encode(&mut encoder, &pattern(size, 0), FrameKind::Delta);
    encode(&mut encoder, &pattern(size, 1), FrameKind::Delta);
    encoder.break_session();
    assert!(encoder.encode(&pattern(size, 2), FrameKind::Delta).is_err());
    // The next call reopens a session, which starts with a keyframe.
    let next = encode(&mut encoder, &pattern(size, 3), FrameKind::Delta);
    assert!(next.is_keyframe());
    let decoded = VtDecoder::new().decode(next.data()).unwrap().unwrap();
    assert_close(&pattern(size, 3), &decoded, "after reopening");
}

#[test]
fn a_broken_decoder_session_is_reopened_on_the_next_keyframe() {
    let size = FrameSize::new(320, 180).unwrap();
    if !video_toolbox_or_skip(size) {
        return;
    }
    let mut encoder = VtEncoder::new();
    let mut decoder = VtDecoder::new();
    let first = encode(&mut encoder, &pattern(size, 0), FrameKind::Delta);
    decoder.decode(first.data()).unwrap().unwrap();
    decoder.break_session();
    let delta = encode(&mut encoder, &pattern(size, 1), FrameKind::Delta);
    assert!(decoder.decode(delta.data()).is_err());
    // Without a keyframe, nothing to decode; with one, a new session.
    let delta = encode(&mut encoder, &pattern(size, 2), FrameKind::Delta);
    assert!(decoder.decode(delta.data()).is_err());
    let sent = pattern(size, 3);
    let key = encode(&mut encoder, &sent, FrameKind::Key);
    let decoded = decoder.decode(key.data()).unwrap().unwrap();
    assert_close(&sent, &decoded, "after reopening");
}
