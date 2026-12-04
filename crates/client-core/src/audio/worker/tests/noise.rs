//! Réducteur « Avancée » figé : le thread de traitement, qui alimente aussi
//! le haut-parleur et lit les commandes, ne l'attend pas au-delà du délai.

use std::time::Instant;

use super::*;
use crate::audio::denoise::fakes::{Scale, stalling};
use crate::audio::denoise::{NoiseStage, REPLY_TIMEOUT};

/// Attente maximale d'une condition qui dépend d'un autre thread.
const DEADLINE: Duration = Duration::from_secs(20);

/// Étage « Avancée » (« Standard » laisse passer le signal) dont le
/// réducteur, construit, se fige dès son premier bloc. La file rendue le
/// libère ; tant qu'elle vit, il reste figé.
fn frozen_stage() -> (NoiseStage, std_mpsc::Sender<()>) {
    let (fake, release) = stalling(0);
    let mut stage = NoiseStage::with(
        NoiseReduction::Advanced,
        Box::new(Scale(1.0)),
        fake.build,
        REPLY_TIMEOUT,
    );
    let deadline = Instant::now() + DEADLINE;
    while !stage.advanced_ready() {
        assert!(Instant::now() < deadline, "réducteur jamais construit");
        std::thread::sleep(Duration::from_millis(1));
    }
    (stage, release)
}

/// La voix continue de partir, et l'interface apprend que « Avancée » est
/// indisponible.
#[test]
fn a_frozen_advanced_denoiser_does_not_hold_the_voice() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let (stage, _release) = frozen_stage();
    rig.worker.capture.replace_noise_stage(stage);
    rig.speak(440.0, 0.3, 500);
    assert_eq!(*rig.noise.borrow(), NoiseStatus::AdvancedUnavailable);
    let frames = rig.sent().len();
    assert!(frames >= 15, "{frames} trames en 500 ms");
}

/// L'arrêt du moteur aboutit même si le réducteur reste figé.
#[test]
fn stop_ends_the_worker_despite_a_frozen_denoiser() {
    let mut rig = rig(plain_settings(), 48_000, 1);
    let (stage, _release) = frozen_stage();
    rig.worker.capture.replace_noise_stage(stage);
    rig.mic
        .write(&sine_at(440.0, 0.3, 48_000 * 150 / 1000, 48_000), identity);
    let Rig {
        worker,
        commands,
        noise,
        mut outgoing,
        ..
    } = rig;
    let (done_tx, done) = std_mpsc::channel();
    std::thread::spawn(move || {
        worker.run();
        let _ = done_tx.send(());
    });
    let deadline = Instant::now() + DEADLINE;
    while *noise.borrow() != NoiseStatus::AdvancedUnavailable {
        assert!(Instant::now() < deadline, "réducteur jamais abandonné");
        std::thread::sleep(Duration::from_millis(1));
    }
    commands.send(Command::Stop).expect("thread de traitement");
    done.recv_timeout(DEADLINE)
        .expect("thread de traitement jamais arrêté");
    assert!(outgoing.try_recv().is_ok(), "aucune trame envoyée");
}
