//! Son du partage regardé (F122, F123) : stéréo, volume, casque coupé, écho.

use super::*;

/// Le partage de `sharer` joue deux secondes stéréo à partir de la trame
/// `first` : 440 Hz à gauche, rien à droite, pendant que le micro capte
/// `echo × ce que joue le haut-parleur` ; rend les trames de voix envoyées.
fn share_over_speaker(rig: &mut Rig, sharer: UserId, first: u64, echo: f32) -> usize {
    use crate::audio::codec::{STEREO_FRAME_SAMPLES, ShareAudioEncoder};
    let left = sine_at(440.0, 0.5, 2 * 48_000, SAMPLE_RATE);
    let mut encoder = ShareAudioEncoder::new().unwrap();
    let mut sent = 0;
    for (index, frame) in left.as_chunks::<FRAME_SAMPLES>().0.iter().enumerate() {
        let mut stereo = [0.0; STEREO_FRAME_SAMPLES];
        for (pair, sample) in stereo.as_chunks_mut::<2>().0.iter_mut().zip(frame) {
            pair[0] = *sample;
        }
        let incoming = IncomingFrame {
            user_id: sharer,
            rtp_time: (first + index as u64) * FRAME_SAMPLES as u64,
            payload: Arc::from(encoder.encode(&stereo).unwrap()),
        };
        rig.share.try_send(incoming).unwrap();
        for _ in 0..2 {
            let heard: Vec<f32> = rig.played[rig.played.len().saturating_sub(480)..]
                .iter()
                .map(|sample| sample * echo)
                .collect();
            rig.tick(&heard);
        }
        sent += rig.sent().len();
    }
    sent
}

#[test]
fn the_share_is_played_in_stereo_at_its_own_volume_and_cut_when_deafened() {
    let mut rig = rig(plain_settings(), SAMPLE_RATE, 2);
    share_over_speaker(&mut rig, user(7), 0, 0.0);
    let (left, right) = (&rig.played[24_000..], &rig.played_right[24_000..]);
    assert!(rms(left) > 0.25, "gauche {}", rms(left));
    assert!(rms(right) < 0.02, "droite {}", rms(right));
    assert!((rising_zero_crossings(left) as i64 - 660).abs() <= 3);

    // Volume du partage à 50 % : le volume des voix n'y change rien.
    rig.commands
        .send(Command::UserVolume(
            user(7),
            UserVolume::from_percent(0).unwrap(),
        ))
        .unwrap();
    rig.commands
        .send(Command::ShareVolume(UserVolume::from_percent(50).unwrap()))
        .unwrap();
    let full = rms(left);
    rig.played.clear();
    rig.played_right.clear();
    share_over_speaker(&mut rig, user(7), 100, 0.0);
    let half = rms(&rig.played[24_000..]);
    assert!((half / full - 0.5).abs() < 0.05, "{half} / {full}");

    // Casque coupé : plus rien du partage.
    rig.commands
        .send(Command::Mute(MuteState::Deafened))
        .unwrap();
    rig.played.clear();
    rig.played_right.clear();
    share_over_speaker(&mut rig, user(7), 200, 0.0);
    assert_eq!(rms(&rig.played[4_800..]), 0.0);
    assert_eq!(rms(&rig.played_right[4_800..]), 0.0);
}

#[test]
fn the_share_heard_by_the_microphone_is_cancelled_like_a_voice() {
    // Le son du partage n'est pas traité, mais il sert de référence à
    // l'annulation d'écho : un spectateur sur haut-parleurs ne le renvoie
    // pas dans le vocal.
    let threshold = VoiceThreshold::from_dbfs(-40.0).unwrap();
    let settings = AudioSettings {
        threshold,
        echo_cancellation: Toggle::On,
        ..plain_settings()
    };
    let mut with = rig(settings.clone(), SAMPLE_RATE, 2);
    let cancelled = share_over_speaker(&mut with, user(7), 0, 0.5);
    let settings = AudioSettings {
        echo_cancellation: Toggle::Off,
        ..settings
    };
    let mut without = rig(settings, SAMPLE_RATE, 2);
    let echoed = share_over_speaker(&mut without, user(7), 0, 0.5);
    assert!(echoed >= 80, "sans annulation : {echoed} trames");
    assert!(
        cancelled * 4 <= echoed,
        "avec annulation : {cancelled} trames sur {echoed}"
    );
}
