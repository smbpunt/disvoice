//! « Avancée » : construction hors du chemin audio, amorçage, prise de
//! relais, abandon d'un réducteur en échec, lent ou figé. Les faux
//! réducteurs sont commandés par le test ; les attentes portent sur des
//! conditions, avec un délai large, jamais sur des durées.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::*;
use crate::audio::denoise::fakes::{FakeBuild, Recorder, failing, stalling};
use crate::audio::test_signals::{rms, white_noise};

/// Délai de réponse quand le réducteur doit toujours répondre : large,
/// pour qu'une machine de CI chargée ne le fasse jamais abandonner.
const PATIENT: Duration = Duration::from_secs(10);

/// Délai de réponse des tests où le réducteur se fige : assez long pour
/// les blocs auxquels il répond, assez court pour ne pas traîner.
const STALL_TIMEOUT: Duration = Duration::from_secs(2);

/// Attente maximale d'une condition qui dépend d'un autre thread.
const DEADLINE: Duration = Duration::from_secs(20);

const N: usize = BLOCK_SAMPLES;

fn stage_with(level: NoiseReduction, fake: &FakeBuild, timeout: Duration) -> NoiseStage {
    NoiseStage::with(
        level,
        Box::new(Scale(0.5)),
        Arc::clone(&fake.build),
        timeout,
    )
}

/// Passe des blocs constants jusqu'à ce que `done` soit vrai ; rend les
/// sorties. Brève pause entre deux blocs : on attend un autre thread.
fn run_until(stage: &mut NoiseStage, value: f32, done: impl Fn(&NoiseStage) -> bool) -> Vec<f32> {
    let deadline = Instant::now() + DEADLINE;
    let mut output = Vec::new();
    loop {
        output.extend(processed(stage, value));
        if done(stage) {
            return output;
        }
        assert!(Instant::now() < deadline, "condition jamais atteinte");
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// F126, changement en cours d'appel : tant que la construction est
/// retenue, RNNoise filtre sans attendre ; puis le passage se fait par un
/// fondu, et le réducteur quitté est rendu.
#[test]
fn advanced_loads_off_the_audio_path_then_takes_over_smoothly() {
    let (fake, go) = FakeBuild::gated(|| Box::new(Scale(0.25)));
    let mut stage = stage_with(NoiseReduction::Standard, &fake, PATIENT);
    let mut output = processed(&mut stage, 0.4).to_vec();
    stage.set(NoiseReduction::Advanced);
    for _ in 0..50 {
        output.extend(processed(&mut stage, 0.4));
    }
    assert!(output.iter().all(|sample| *sample == 0.2));
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    go.send(()).expect("feu vert");
    output.extend(run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Advanced
    }));
    output.extend(processed(&mut stage, 0.4));
    assert_eq!(output.last(), Some(&0.1));
    assert!(largest_step(&output) <= 0.1 / N as f32 + 1e-6);

    stage.set(NoiseReduction::Standard);
    assert!(stage.advanced.slot.is_ready());
    processed(&mut stage, 0.4);
    assert!(matches!(stage.advanced.slot, hosted::Slot::Empty));
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    assert_eq!(fake.count(), 1);
}

/// Amorçage puis relais : chaque bloc arrive une seule fois au réducteur
/// « Avancée » (à état), dans l'ordre, sans bloc rejoué au relais.
#[test]
fn each_block_reaches_advanced_once_in_order() {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let recorded = Arc::clone(&seen);
    let (fake, go) = FakeBuild::gated(move || Box::new(Recorder(Arc::clone(&recorded))));
    let mut stage = stage_with(NoiseReduction::Standard, &fake, PATIENT);
    stage.set(NoiseReduction::Advanced);
    go.send(()).expect("feu vert");
    let deadline = Instant::now() + DEADLINE;
    let (mut index, mut relayed) = (0.0, 0);
    while relayed < 10 {
        let mut block = [index; N];
        stage.process(&mut block);
        index += 1.0;
        if stage.applied() == NoiseReduction::Advanced {
            relayed += 1;
        } else {
            assert!(Instant::now() < deadline, "« Avancée » jamais appliquée");
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    let seen = seen.lock().expect("journal du faux").clone();
    assert!(seen.len() >= WARMUP_BLOCKS + 10, "{seen:?}");
    assert!(
        seen.windows(2).all(|pair| pair[1] == pair[0] + 1.0),
        "blocs reçus : {seen:?}"
    );
    assert_eq!(seen.last(), Some(&(index - 1.0)));
}

/// Construction en échec : « Standard » reste appliqué, l'état le dit, et
/// rien n'est réessayé avant un nouveau choix du niveau.
#[test]
fn a_failed_load_keeps_standard_and_is_reported() {
    let fake = failing();
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    assert_eq!(stage.applied(), NoiseReduction::Standard);
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert!(output.iter().all(|sample| *sample == 0.2));
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    stage.set(NoiseReduction::Advanced);
    assert_eq!(stage.status(), NoiseStatus::AdvancedUnavailable);
    assert_eq!(fake.count(), 1, "pas de nouvel essai");

    stage.set(NoiseReduction::Off);
    assert_eq!(stage.status(), NoiseStatus::AsChosen);
    processed(&mut stage, 0.4);
    stage.set(NoiseReduction::Advanced);
    run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert_eq!(fake.count(), 2, "nouvel essai au nouveau choix");
}

/// Niveau quitté avant la fin de la construction : elle est abandonnée.
#[test]
fn an_abandoned_load_leaves_the_chosen_level() {
    let (fake, _go) = FakeBuild::gated(|| Box::new(Scale(0.25)));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    stage.set(NoiseReduction::Off);
    processed(&mut stage, 0.4);
    assert!(matches!(stage.advanced.slot, hosted::Slot::Empty));
    assert_eq!(processed(&mut stage, 0.4), [0.4; N]);
}

/// Réducteur qui se fige en plein appel : le bloc en cours est rendu par
/// RNNoise après le délai, le réducteur est abandonné, sa réponse en retard
/// n'est jamais prise pour celle d'un bloc suivant, et rien n'est
/// réessayé.
#[test]
fn a_slow_advanced_denoiser_is_dropped_for_standard() {
    let (fake, release) = stalling(WARMUP_BLOCKS + 3);
    let mut stage = stage_with(NoiseReduction::Standard, &fake, STALL_TIMEOUT);
    stage.set(NoiseReduction::Advanced);
    run_until(&mut stage, 0.4, |stage| {
        stage.applied() == NoiseReduction::Advanced
    });
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert_eq!(output[output.len() - N..], [0.2; N]);
    assert_eq!(stage.applied(), NoiseReduction::Standard);
    release.send(()).expect("réponse en retard");
    for _ in 0..20 {
        assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
    }
    assert_eq!(stage.status(), NoiseStatus::AdvancedUnavailable);
    assert_eq!(fake.count(), 1);
}

/// Réducteur qui panique au premier bloc (comme libDF en erreur grave).
struct Panicking;

impl Denoiser for Panicking {
    fn denoise(&mut self, _: &mut [f32; BLOCK_SAMPLES]) {
        panic!("panique de test du réducteur hébergé");
    }
}

/// Thread du réducteur arrêté (panique) : aucun blocage, « Standard » est
/// appliqué au lieu du signal brut.
#[test]
fn a_crashed_advanced_denoiser_falls_back_to_standard() {
    let fake = FakeBuild::new(|| Ok(Box::new(Panicking)));
    let mut stage = stage_with(NoiseReduction::Advanced, &fake, PATIENT);
    let output = run_until(&mut stage, 0.4, |stage| {
        stage.status() == NoiseStatus::AdvancedUnavailable
    });
    assert!(output.iter().all(|sample| *sample == 0.2));
    assert_eq!(processed(&mut stage, 0.4), [0.2; N]);
}

/// Le vrai DeepFilterNet, choisi en cours d'appel sur du bruit : aucun
/// échantillon invalide, puis plus de 10 dB de bruit en moins.
#[test]
fn real_deepfilter_chosen_mid_call() {
    let build: Build = Arc::new(deepfilter::build);
    let mut stage = NoiseStage::with(
        NoiseReduction::Standard,
        Box::new(Rnnoise::new()),
        build,
        PATIENT,
    );
    let noise = white_noise(0.05, 48_000, 8);
    let blocks = noise.as_chunks::<BLOCK_SAMPLES>().0;
    stage.set(NoiseReduction::Advanced);
    let deadline = Instant::now() + DEADLINE;
    let mut output = Vec::new();
    for chunk in blocks.iter().cycle() {
        let mut block = *chunk;
        stage.process(&mut block);
        output.extend_from_slice(&block);
        if stage.applied() == NoiseReduction::Advanced {
            break;
        }
        assert!(Instant::now() < deadline, "« Avancée » jamais prête");
        std::thread::sleep(Duration::from_millis(1));
    }
    for chunk in blocks {
        let mut block = *chunk;
        stage.process(&mut block);
        output.extend_from_slice(&block);
    }
    assert!(output.iter().all(|sample| sample.is_finite()));
    let tail = &output[output.len() - 24_000..];
    let reduction_db = 20.0 * (rms(&noise[24_000..]) / rms(tail)).log10();
    assert!(reduction_db > 10.0, "réduction de {reduction_db} dB");
}
