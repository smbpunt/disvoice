//! Memory of the decoded photos without a window: each photo decoded by
//! `decode_still` (the cache's own decoder) into a `RenderImage`, held
//! as the cache holds them while the thread is on screen, then dropped.
//! It does not depend on any draw; GPUI's atlas copy (one texture per
//! image, the same size, on the GPU side) is not in it.

use std::sync::Arc;
use std::time::{Duration, Instant};

use disvoice_client_core::app::{PictureUse, decode_still};
use gpui::RenderImage;

use crate::mem;
use crate::photos::Data;

/// Distinct authors among the thread rows a screen lays out (visible
/// rows plus the 600 pt overdraw): counted on the thread itself, rows of
/// about 60 pt, 900 pt window, so a window of 25 consecutive messages.
const ROWS_LAID_OUT: usize = 25;

pub fn run(data: &Data, shared: bool) -> anyhow::Result<()> {
    let authors = (0..data.messages.len().saturating_sub(ROWS_LAID_OUT))
        .map(|from| {
            let mut seen: Vec<usize> = data.messages[from..from + ROWS_LAID_OUT]
                .iter()
                .map(|m| m.author)
                .collect();
            seen.sort_unstable();
            seen.dedup();
            seen
        })
        .max_by_key(Vec::len)
        .unwrap_or_default();
    // The thread's photos, then the list's 50 (the same ones if shared).
    let mut wanted: Vec<(&str, usize)> = authors.iter().map(|a| ("thread", *a)).collect();
    if !shared {
        wanted.extend((0..data.members.len()).map(|m| ("members", m)));
    } else {
        wanted = (0..data.members.len()).map(|m| ("shared", m)).collect();
    }
    std::thread::sleep(Duration::from_millis(300));
    let (f0, r0) = mem::now();
    let started = Instant::now();
    let mut held = Vec::new();
    let mut side = 0;
    for (_, member) in &wanted {
        let m = &data.members[*member];
        let bytes = m.small.clone().unwrap_or_else(|| m.photo.clone());
        let frame = decode_still(&bytes, PictureUse::Thumbnail)?;
        side = frame.buffer().width();
        held.push(Arc::new(RenderImage::new([frame])));
    }
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    std::thread::sleep(Duration::from_millis(300));
    let (f1, r1) = mem::now();
    drop(held);
    std::thread::sleep(Duration::from_millis(1000));
    let (f2, r2) = mem::now();
    let mb = mem::mb;
    println!(
        "HORS_FENETRE cote={side}px images={} (auteurs a l'ecran={}, partage={shared}) decodage={ms:.1}ms ({:.2} ms/photo) | tenues : empreinte {:+.1}Mo rss {:+.1}Mo | rendues +1s : empreinte {:+.1}Mo rss {:+.1}Mo | theorique CPU {:.1}Mo (+ autant dans l'atlas)",
        wanted.len(),
        authors.len(),
        ms / wanted.len() as f64,
        mb(f1) - mb(f0),
        mb(r1) - mb(r0),
        mb(f2) - mb(f0),
        mb(r2) - mb(r0),
        (wanted.len() as f64) * f64::from(side * side * 4) / 1_048_576.0,
    );
    Ok(())
}
