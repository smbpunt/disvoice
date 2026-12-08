//! Mesures du prototype, écrites sur la sortie standard, puis fermeture.

use std::process::Command;
use std::time::{Duration, Instant};

use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window, px, size};

use crate::{Backdrop, Track};

/// Fils utilisés par le calcul de l'image entière.
pub fn threads() -> usize {
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4)
}

pub fn start(window: &mut Window, cx: &mut Context<Backdrop>) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        if let Err(error) = run(this, cx).await {
            println!("erreur : {error}");
        }
        let _ = cx.update(|_, cx| cx.quit());
    })
}

async fn sleep(cx: &AsyncWindowContext, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

async fn run(this: WeakEntity<Backdrop>, cx: &mut AsyncWindowContext) -> anyhow::Result<()> {
    sleep(cx, 1500).await;
    let (job, requested, track, probe, shot) = this.update_in(cx, |this, window, _| {
        (
            this.job(window),
            this.requested(),
            this.args_track(),
            this.probe(),
            this.shot_path(),
        )
    })?;
    let pid = std::process::id();
    println!(
        "piste={:?} theme={:?} demande={}x{} fenetre={}x{} echelle={} pixels={}x{} fils={}",
        track,
        job.mode,
        requested.0,
        requested.1,
        job.width,
        job.height,
        job.scale,
        (job.width * job.scale).round(),
        (job.height * job.scale).round(),
        job.threads
    );

    // 2. Mémoire avant et après l'affichage du fond.
    let before = memory(pid);
    this.update_in(cx, |this, window, cx| this.show(window, cx))?;
    sleep(cx, 2500).await;
    let after = memory(pid);
    println!(
        "memoire_avant rss={} Ko footprint={} ; apres rss={} Ko footprint={} ; ajout_rss={} Ko",
        before.0,
        before.1,
        after.0,
        after.1,
        after.0 as i64 - before.0 as i64
    );

    // 3. Images dessinées fenêtre au repos pendant 10 s.
    probe.renders.set(0);
    probe.paints.set(0);
    sleep(cx, 10_000).await;
    println!(
        "repos_10s renders={} paints={}",
        probe.renders.get(),
        probe.paints.get()
    );

    if let Some(path) = shot {
        let bounds = this.update_in(cx, |_, window, _| window.bounds())?;
        let region = format!(
            "{},{},{},{}",
            f32::from(bounds.origin.x),
            f32::from(bounds.origin.y),
            f32::from(bounds.size.width),
            f32::from(bounds.size.height)
        );
        let status = Command::new("screencapture")
            .args(["-x", "-R", &region])
            .arg(&path)
            .status();
        println!(
            "capture {} : {:?}",
            path.display(),
            status.map(|s| s.success())
        );
    }

    // 4. Redimensionnement piloté pendant 5 s.
    let (w0, h0) = (job.width, job.height);
    probe.stamps.borrow_mut().clear();
    let renders0 = probe.renders.get();
    probe.recording.set(true);
    let start = Instant::now();
    let mut resizes = 0u32;
    while start.elapsed() < Duration::from_secs(5) {
        let t = start.elapsed().as_secs_f32();
        let f = 0.85 + 0.15 * (std::f32::consts::TAU * t / 2.5).cos();
        this.update_in(cx, |_, window, _| {
            window.resize(size(px((w0 * f).round()), px((h0 * f).round())))
        })?;
        resizes += 1;
        sleep(cx, 8).await;
    }
    probe.recording.set(false);
    let renders = probe.renders.get() - renders0;
    this.update_in(cx, |_, window, _| window.resize(size(px(w0), px(h0))))?;
    sleep(cx, 2000).await;
    let stamps = probe.stamps.borrow().clone();
    let intervals: Vec<f64> = stamps
        .windows(2)
        .map(|w| (w[1] - w[0]).as_secs_f64() * 1000.0)
        .collect();
    let (changes, installs) = this.update_in(cx, |this, _, _| (this.recomputes, this.installs))?;
    println!(
        "redim_5s demandes={} images={} renders={} intervalle_ms p50={:.2} p95={:.2} max={:.2} changements_taille={} images_fond_installees={}",
        resizes,
        stamps.len(),
        renders,
        percentile(&intervals, 50.0),
        percentile(&intervals, 95.0),
        percentile(&intervals, 100.0),
        changes,
        installs
    );
    // 1. Temps de calcul, à la taille demandée, hors du fil de l'interface.
    let mut timing = job;
    timing.width = requested.0;
    timing.height = requested.1;
    let (multi, single) = cx
        .background_executor()
        .spawn(async move {
            let time = |job: crate::Job, n: usize| -> Vec<f64> {
                (0..n)
                    .map(|_| {
                        let t = Instant::now();
                        let r = job.run();
                        let d = t.elapsed().as_secs_f64() * 1000.0;
                        drop(r);
                        d
                    })
                    .collect()
            };
            let multi = time(timing, 10);
            let mut one = timing;
            one.threads = 1;
            let single = if timing.track == Track::A {
                time(one, 3)
            } else {
                Vec::new()
            };
            (multi, single)
        })
        .await;
    println!(
        "calcul_ms median={:.2} min={:.2} max={:.2} (10 calculs, {} fils) ; 1 fil median={}",
        percentile(&multi, 50.0),
        percentile(&multi, 0.0),
        percentile(&multi, 100.0),
        job.threads,
        if single.is_empty() {
            "-".to_string()
        } else {
            format!("{:.2}", percentile(&single, 50.0))
        }
    );

    let end = memory(pid);
    println!("memoire_fin rss={} Ko footprint={}", end.0, end.1);
    Ok(())
}

fn percentile(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let rank = (p / 100.0 * (v.len() - 1) as f64).round() as usize;
    v[rank.min(v.len() - 1)]
}

/// RSS en Ko (`ps`) et empreinte physique (`footprint`, mémoire du GPU comprise).
fn memory(pid: u32) -> (u64, String) {
    let rss = Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(0);
    let footprint = Command::new("footprint")
        .args(["-p", &pid.to_string()])
        .output()
        .ok()
        .and_then(|o| {
            let text = String::from_utf8_lossy(&o.stdout).to_string();
            text.split("Footprint: ")
                .nth(1)
                .and_then(|rest| rest.split(" (").next().map(str::to_string))
        })
        .unwrap_or_else(|| "?".to_string());
    (rss, footprint)
}
