//! Banc de mémoire du spectateur (T31) : un partage 1440p regardé pendant
//! quelques minutes, chaque image décodée convertie en BGRA comme le fait
//! l'affichage par image du client. La mémoire résidente du processus est
//! relevée après la mise en route puis à la fin ; elle doit rester stable.
//!
//! Ignoré par défaut (plusieurs minutes, OpenH264 logiciel en 1440p) :
//!
//! ```text
//! DISVOICE_MEMORY_SECONDS=180 cargo test --release -p disvoice-client-core \
//!     --lib the_viewer_memory_stays_stable_at_1440p -- --ignored --nocapture
//! ```
//!
//! Le processus de test contient aussi le serveur, la mire et l'encodeur du
//! partageur : le chiffre absolu majore celui du seul spectateur.

use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use super::super::fake::NoShareAudio;
use super::{Peer, WAIT, server};
use crate::media::{Definition, FrameSize, ShareQuality, VideoFrame};

/// Durée de la mesure par défaut, mise en route comprise.
const DEFAULT_SECONDS: u64 = 180;

/// Mise en route : allocateur, tampons de l'encodeur et du décodeur.
const WARM_UP: Duration = Duration::from_secs(15);

/// Intervalle entre deux relevés.
const SAMPLE_EVERY: Duration = Duration::from_secs(10);

/// Croissance tolérée entre le début et la fin, en Kio.
const MAX_GROWTH_KIB: u64 = 32 * 1024;

/// Mémoire résidente du processus, en Kio (`ps`, macOS et Linux).
fn resident_kib() -> u64 {
    let pid = std::process::id().to_string();
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid])
        .output()
        .unwrap();
    String::from_utf8_lossy(&output.stdout)
        .trim()
        .parse()
        .unwrap()
}

/// Durée demandée par `DISVOICE_MEMORY_SECONDS`.
fn duration() -> Duration {
    let seconds = std::env::var("DISVOICE_MEMORY_SECONDS")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(DEFAULT_SECONDS);
    Duration::from_secs(seconds)
}

/// Convertit l'image comme l'affichage par image du client : un tampon
/// neuf par image, qui vit jusqu'à ce que l'image suivante le remplace.
fn display(frame: &VideoFrame, shown: &mut Option<Vec<u8>>) {
    let mut bgra = Vec::new();
    frame.write_bgra(&mut bgra);
    assert_eq!(bgra.len(), frame.size().pixels() * 4);
    *shown = Some(bgra);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "banc de plusieurs minutes, lancé à la main"]
async fn the_viewer_memory_stays_stable_at_1440p() {
    let data = tempfile::tempdir().unwrap();
    let server = server(&data).await;
    let mut alice = Peer::join(&server, "alice").await;
    let mut bob = Peer::join(&server, "bob").await;
    alice.quality = ShareQuality {
        definition: Definition::Source,
        ..ShareQuality::default()
    };
    alice
        .share_pattern(FrameSize::QUAD_HD, 1, Box::new(NoShareAudio))
        .await;
    let _audio = bob.watch(alice.id()).await;

    let mut frames = bob.share.frames().expect("partage regardé");
    let total = duration();
    let started = Instant::now();
    let mut shown = None;
    let mut converted = 0u64;
    let mut samples: Vec<(u64, u64)> = Vec::new();
    let mut next_sample = started + WARM_UP;
    while started.elapsed() < total {
        let changed = tokio::time::timeout(WAIT, frames.changed()).await;
        changed
            .expect("plus d'image")
            .expect("fil de décodage arrêté");
        let frame: Option<Arc<VideoFrame>> = frames.borrow_and_update().clone();
        if let Some(frame) = frame {
            assert_eq!(frame.size(), FrameSize::QUAD_HD, "image d'une autre taille");
            display(&frame, &mut shown);
            converted += 1;
        }
        if Instant::now() >= next_sample {
            samples.push((started.elapsed().as_secs(), resident_kib()));
            next_sample += SAMPLE_EVERY;
        }
    }
    samples.push((started.elapsed().as_secs(), resident_kib()));

    let (_, first) = samples[0];
    let (_, last) = samples[samples.len() - 1];
    let peak = samples.iter().map(|&(_, kib)| kib).max().unwrap_or(last);
    println!("T31_MEMORY images={converted} relevés (s, Kio)={samples:?}");
    println!("T31_MEMORY début={first} Kio fin={last} Kio pic={peak} Kio");
    assert!(converted > 0, "aucune image convertie");
    assert!(
        last <= first + MAX_GROWTH_KIB,
        "mémoire en hausse : {first} Kio puis {last} Kio"
    );
}
