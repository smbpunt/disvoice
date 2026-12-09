//! Mesures du prototype, écrites sur la sortie standard, puis fermeture.
//!
//! Aucun événement du système. Clics : `Window::dispatch_event` n'est pas
//! appelable hors de GPUI 0.2.2 (son type de retour est `pub(crate)`) ; un
//! clic programmé appelle donc le hit-test qu'emprunte l'événement :
//! `TextLayout::index_for_position` (celui d'`InteractiveText`) pour le
//! fil, `Composer::index_for_point` (celui de `mouse_down`) pour la
//! saisie, puis compare l'indice obtenu à l'indice attendu. La frappe passe par le
//! chemin de la méthode de saisie (`TextField::replace`), le défilement
//! par les poignées de défilement. Un « dessin » est un passage dans le
//! `paint` d'un `canvas` posé sur toute la fenêtre.

use std::ops::Range;
use std::process::Command;
use std::rc::Rc;
use std::time::{Duration, Instant};

use anyhow::anyhow;
use gpui::{
    AsyncWindowContext, Context, Pixels, Point, Task, TextLayout, WeakEntity, Window, point, px,
};

use crate::composer::{self, LS};
use crate::doc::{self, Rng};
use crate::rich::{self, Hit, Shared, Target};
use crate::{Probe, Proto, ThreadKind};

pub fn start(window: &mut Window, cx: &mut Context<Proto>) -> Task<()> {
    // Garde-fou : la fenêtre ne reste jamais plus de 300 s.
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(300));
        println!("garde-fou : arrêt après 300 s");
        std::process::exit(2);
    });
    cx.spawn_in(window, async move |this, cx| {
        if let Err(error) = run(this, cx).await {
            println!("erreur : {error:#}");
        }
        let _ = cx.update(|_, cx| cx.quit());
    })
}

pub(crate) async fn sleep(cx: &AsyncWindowContext, ms: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(ms))
        .await;
}

/// Attend le premier dessin après `t0` ; rend son délai en ms.
async fn paint_after(probe: &Rc<Probe>, cx: &AsyncWindowContext, t0: Instant) -> Option<f64> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        if let Some((at, _)) = probe
            .stamps
            .borrow()
            .iter()
            .rev()
            .find(|(at, _)| *at >= t0)
            .copied()
        {
            // Le premier après t0 : on remonte tant que le précédent est encore après t0.
            let stamps = probe.stamps.borrow();
            let first = stamps
                .iter()
                .find(|(s, _)| *s >= t0)
                .map(|(s, _)| *s)
                .unwrap_or(at);
            return Some((first - t0).as_secs_f64() * 1000.0);
        }
        sleep(cx, 1).await;
    }
    None
}

/// Attend `n` dessins de plus.
pub(crate) async fn frames(probe: &Rc<Probe>, cx: &AsyncWindowContext, n: u64) {
    let target = probe.paints.get() + n;
    let start = Instant::now();
    while start.elapsed() < Duration::from_millis(500) {
        if probe.paints.get() >= target {
            return;
        }
        sleep(cx, 1).await;
    }
}

fn pct(values: &[f64], p: f64) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    let mut v = values.to_vec();
    v.sort_by(f64::total_cmp);
    let rank = (p / 100.0 * (v.len() - 1) as f64).round() as usize;
    v[rank.min(v.len() - 1)]
}

fn summary(values: &[f64]) -> String {
    format!(
        "n={} p50={:.2} p95={:.2} max={:.2}",
        values.len(),
        pct(values, 50.0),
        pct(values, 95.0),
        pct(values, 100.0)
    )
}

/// RSS du processus en Ko (`ps`).
pub(crate) fn rss_kb() -> u64 {
    Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(0)
}

pub(crate) fn mb(kb: i64) -> String {
    format!("{:.1} Mo", kb as f64 / 1024.0)
}

/// Intervalles entre dessins consécutifs, et travail par image (début du
/// `render` → `paint`), depuis l'indice `from` des horodatages.
fn intervals(probe: &Rc<Probe>, from: usize) -> (Vec<f64>, Vec<f64>) {
    let stamps = probe.stamps.borrow();
    let s = &stamps[from.min(stamps.len())..];
    let gaps = s
        .windows(2)
        .map(|w| (w[1].0 - w[0].0).as_secs_f64() * 1000.0)
        .collect();
    let work = s
        .iter()
        .map(|(p, r)| (*p - *r).as_secs_f64() * 1000.0)
        .collect();
    (gaps, work)
}

async fn run(this: WeakEntity<Proto>, cx: &mut AsyncWindowContext) -> anyhow::Result<()> {
    sleep(cx, 1500).await;
    let (probe, args) = this.update(cx, |t, _| (t.probe.clone(), t.args.clone()))?;
    let (bounds, scale) = cx.update(|w, _| (w.bounds(), w.scale_factor()))?;
    println!(
        "config theme={:?} fil={:?} saut={:?} limite={} italique={:?} code={} selecteur={:?} cas_selecteur={:?} fenetre={}x{} echelle={}",
        args.theme,
        args.thread,
        args.jump,
        args.limit,
        args.italic,
        args.mono_family,
        args.picker,
        args.picker_case,
        f32::from(bounds.size.width),
        f32::from(bounds.size.height),
        scale
    );
    // Face retenue par le système de texte pour l'italique et le code.
    let italic = this.update(cx, |t, _| t.data.borrow().fonts.italic_family.clone())?;
    let faces = cx.update(|_, cx| {
        let ts = cx.text_system();
        let fonts = [
            gpui::font("Geist"),
            gpui::font(italic).italic(),
            gpui::font(args.mono_family.clone()),
        ];
        fonts
            .iter()
            .map(|f| {
                let id = ts.resolve_font(f);
                let got = ts.get_font_for_id(id);
                format!(
                    "{}/{:?} -> id {:?} {:?}",
                    f.family,
                    f.style,
                    id,
                    got.map(|g| (g.family, g.style, g.weight))
                )
            })
            .collect::<Vec<_>>()
    })?;
    println!("faces {faces:?}");
    let only = args.only.clone().unwrap_or_else(|| "abcd".into());
    if only.contains('a') || only.contains('d') {
        thread_tests(&this, &probe, cx, &args, &only).await?;
    } else {
        this.update(cx, |t, cx| t.load(cx))?;
        sleep(cx, 1000).await;
    }
    if only.contains('b') {
        composer_tests(&this, &probe, cx, &args).await?;
    }
    if only.contains('c') {
        match args.picker_case {
            Some(case) => crate::picker_mem::run(&this, &probe, cx, case).await?,
            None => picker_tests(&this, &probe, cx).await?,
        }
    }
    println!("fin rss={}", mb(rss_kb() as i64));
    Ok(())
}

async fn thread_tests(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    args: &crate::Args,
    only: &str,
) -> anyhow::Result<()> {
    // Mémoire avant et après le fil.
    let rss0 = rss_kb() as i64;
    this.update(cx, |t, cx| t.load(cx))?;
    sleep(cx, 2500).await;
    let rss1 = rss_kb() as i64;
    let (count, avg) = this.update(cx, |t, _| {
        let d = t.data.borrow();
        let n = d.messages.len();
        let chars: usize = d.messages.iter().map(|m| m.chars()).sum();
        (n, chars as f64 / n.max(1) as f64)
    })?;
    println!("a.fil messages={count} caracteres_moyens={avg:.0}");
    let diag = this.update(cx, |t, _| {
        let d = t.data.borrow();
        format!(
            "diag renders={} paints={} montres={} fenetre_fil={:?} blocs_mis_en_page={} messages_places={} decalage={:?} max={:?}",
            t.probe.renders.get(),
            t.probe.paints.get(),
            t.shown,
            t.viewport.get(),
            d.layouts.len(),
            d.placed.len(),
            t.scroll.offset(),
            t.scroll.max_offset()
        )
    })?;
    println!("{diag}");

    // Capture (thème clair) : bas du fil, message vitrine.
    if let Some(path) = args.shot.clone() {
        sleep(cx, 500).await;
        shot(&path);
    }

    scroll_whole(this, probe, cx).await?;
    let rss2 = rss_kb() as i64;
    println!(
        "a.memoire avant_fil={} apres_fil={} apres_defilement={} ajout={} ajout_apres_defilement={}",
        mb(rss0),
        mb(rss1),
        mb(rss2),
        mb(rss1 - rss0),
        mb(rss2 - rss0)
    );

    // Repos : 10 s sans rien demander.
    sleep(cx, 1000).await;
    let (r0, p0) = (probe.renders.get(), probe.paints.get());
    sleep(cx, 10_000).await;
    println!(
        "a.repos_10s renders={} paints={}",
        probe.renders.get() - r0,
        probe.paints.get() - p0
    );

    if only.contains('a') {
        link_clicks(this, probe, cx, count, args.seed).await?;
    }
    if only.contains('d') {
        jumps(this, probe, cx, count, args.seed).await?;
    }
    Ok(())
}

/// Position lue après un dessin : (message, décalage) en haut du fil.
fn top_of(t: &Proto) -> (usize, f32) {
    match t.args.thread {
        ThreadKind::List => {
            let o = t.list.logical_scroll_top();
            (t.first + o.item_ix, f32::from(o.offset_in_item))
        }
        ThreadKind::Plain => (0, -f32::from(t.scroll.offset().y)),
    }
}

/// Défilement piloté du bas vers le haut, 40 points par pas, un pas par
/// image. Après chaque dessin, la position est relue : elle doit changer à
/// chaque pas, et le haut du fil doit être atteint.
async fn scroll_whole(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<()> {
    let from = probe.stamps.borrow().len();
    let start = Instant::now();
    let first_top = this.update(cx, |t, _| {
        (top_of(t), t.list.logical_scroll_top().item_ix >= t.shown)
    })?;
    let (mut steps, mut stuck, mut prev) = (0, 0, first_top.0);
    let mut trail = Vec::new();
    let mut reached = false;
    while start.elapsed() < Duration::from_secs(60) {
        this.update(cx, |t, cx| {
            t.scroll_by(-40.);
            cx.notify();
        })?;
        frames(probe, cx, 1).await;
        let (now, at_top) = this.update(cx, |t, _| {
            let now = top_of(t);
            let at_top = match t.args.thread {
                ThreadKind::List => now.0 == t.first && now.1 <= 0.0,
                ThreadKind::Plain => now.1 <= 0.0,
            };
            (now, at_top)
        })?;
        steps += 1;
        if now == prev {
            stuck += 1;
        }
        if steps % 100 == 1 {
            trail.push(format!("{}:{:.0}", now.0, now.1));
        }
        prev = now;
        if at_top {
            reached = true;
            break;
        }
    }
    let duration = start.elapsed().as_secs_f64();
    frames(probe, cx, 2).await;
    let (gaps, work) = intervals(probe, from);
    println!(
        "a.defilement depart={}:{:.0} (bas_sans_haut_logique={}) pas={steps} pas_sans_changement={stuck} haut_atteint={reached} arrivee={}:{:.0} duree_s={duration:.1}",
        first_top.0.0, first_top.0.1, first_top.1, prev.0, prev.1
    );
    println!("a.defilement_trace (message:decalage tous les 100 pas) {trail:?}");
    println!(
        "a.defilement_ms intervalle {} ; travail_par_image {}",
        summary(&gaps),
        summary(&work)
    );
    Ok(())
}

/// Cas de clic dans le fil : bloc visé et cible.
#[derive(Clone, Copy, Debug)]
enum ClickCase {
    /// Premier lien du paragraphe principal.
    FirstLink,
    /// Second lien du paragraphe principal (un message sur trois en a un).
    SecondLink,
    /// Spoiler du paragraphe principal.
    Spoiler,
    /// Spoiler d'une citation (bloc 1, un message sur quatre).
    QuoteSpoiler,
    /// Lien du deuxième élément d'une liste (un message sur quatre).
    ListLink,
}

impl ClickCase {
    const ALL: [Self; 5] = [
        Self::FirstLink,
        Self::SecondLink,
        Self::Spoiler,
        Self::QuoteSpoiler,
        Self::ListLink,
    ];

    /// Bloc visé du message `msg`.
    fn block(self, msg: usize) -> Option<usize> {
        match self {
            Self::FirstLink | Self::SecondLink | Self::Spoiler => Some(0),
            Self::QuoteSpoiler => msg.is_multiple_of(4).then_some(1),
            Self::ListLink => (msg % 4 == 2).then_some(4 + 32 + 1),
        }
    }

    /// Rang de la plage visée parmi les cibles du bloc.
    fn target(self, targets: &[(Range<usize>, Target)]) -> Option<usize> {
        let of = |link: bool| {
            (0..targets.len())
                .filter(move |&i| matches!(targets[i].1, Target::Link(_)) == link)
                .collect::<Vec<_>>()
        };
        match self {
            Self::FirstLink | Self::ListLink => of(true).first().copied(),
            Self::SecondLink => of(true).get(1).copied(),
            Self::Spoiler | Self::QuoteSpoiler => of(false).first().copied(),
        }
    }
}

/// Point visé : caractère `index` du bloc, à la fraction `frac` de sa
/// largeur. Positions lues sur la mise en page de GPUI
/// (`TextLayout::position_for_index`), sans passer par le hit-test.
fn glyph_point(layout: &TextLayout, index: usize, frac: f32) -> Option<Point<Pixels>> {
    let text = layout.text();
    let next = index + text[index..].chars().next()?.len_utf8();
    let a = layout.position_for_index(index)?;
    let b = layout.position_for_index(next)?;
    // Un caractère qui ouvre une ligne repliée est placé par GPUI en fin de
    // la ligne précédente : il commence en fait au bord gauche.
    let (x0, y) = if (b.y - a.y).abs() < px(0.5) {
        (a.x, a.y)
    } else {
        (layout.bounds().left(), b.y)
    };
    Some(point(x0 + (b.x - x0) * frac, y + layout.line_height() / 2.))
}

/// Cible tirée pour un clic : plage attendue, point, rangée visuelle.
type Picked = (
    usize,
    Point<Pixels>,
    usize,
    TextLayout,
    Vec<(Range<usize>, Target)>,
);

fn pick_target(
    data: &Shared,
    msg: usize,
    block: usize,
    case: ClickCase,
    pick: usize,
    frac: f32,
) -> Option<Picked> {
    let d = data.borrow();
    if d.placed.get(&msg).map(|p| p.0) != Some(d.frame) {
        return None;
    }
    let (layout, targets) = d.layouts.get(&(msg, block))?;
    let r = case.target(targets)?;
    let range = targets[r].0.clone();
    let text = layout.text();
    let chars: Vec<usize> = text[range.clone()]
        .char_indices()
        .map(|(i, _)| range.start + i)
        .collect();
    let at = glyph_point(layout, chars[pick % chars.len()], frac)?;
    let row = ((at.y - layout.bounds().top()) / layout.line_height()) as usize;
    Some((r, at, row, layout.clone(), targets.clone()))
}

/// Clics programmés dans le fil. Pour chaque clic : un cas (bloc et
/// cible), un caractère de la plage et une fraction de sa largeur tirés au
/// hasard ; la plage attendue est connue par construction. Le chemin
/// d'`InteractiveText` (hit-test `TextLayout::index_for_position`, première
/// plage qui contient l'indice, puis le gestionnaire du clic) donne la
/// plage reçue ; `hits` est relu et un spoiler cliqué doit changer d'état.
async fn link_clicks(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    count: usize,
    seed: u64,
) -> anyhow::Result<()> {
    const CLICKS: usize = 40;
    let data = this.update(cx, |t, _| t.data.clone())?;
    let mut rng = Rng::new(seed ^ 0xC11C);
    let (mut ok, mut done, mut tries) = (0, 0, 0);
    let mut per_case = [(0usize, 0usize); 5];
    let (mut wrapped_rows, mut flips, mut spoilers) = (0, 0, 0);
    let mut fails = Vec::new();
    while done < CLICKS && tries < 2000 {
        tries += 1;
        let case_ix = done % ClickCase::ALL.len();
        let case = ClickCase::ALL[case_ix];
        let msg = rng.below(count - 1);
        let Some(block) = case.block(msg) else {
            continue;
        };
        this.update(cx, |t, cx| t.jump(msg, cx))?;
        frames(probe, cx, 3).await;
        let frac = 0.1 + 0.8 * (rng.below(1000) as f32 / 1000.0);
        let pick = rng.below(1 << 20);
        let Some((want, at, row, layout, targets)) =
            pick_target(&data, msg, block, case, pick, frac)
        else {
            continue;
        };
        let viewport = this.update(cx, |t, _| t.list.viewport_bounds())?;
        if !viewport.contains(&at) {
            continue;
        }
        let spoiler = match &targets[want].1 {
            Target::Spoiler(n) => Some(*n),
            Target::Link(_) => None,
        };
        let (hits0, shown0) = {
            let d = data.borrow();
            (
                d.hits.len(),
                spoiler.map(|n| d.revealed.contains(&(msg, n))),
            )
        };
        // Chemin d'`InteractiveText::paint` : indice sous le point, première
        // plage qui le contient, puis le gestionnaire du clic.
        let got = layout
            .index_for_position(at)
            .ok()
            .and_then(|ix| targets.iter().position(|(r, _)| r.contains(&ix)));
        if let Some(r) = got {
            rich::apply_click(&data, msg, block, r, &targets);
            this.update(cx, |_, cx| cx.notify())?;
        }
        frames(probe, cx, 1).await;
        let (hit_ok, flipped) = {
            let d = data.borrow();
            let hit_ok = d.hits.len() == hits0 + 1
                && d.hits.last()
                    == Some(&Hit {
                        msg,
                        block,
                        range: want,
                    });
            let shown1 = spoiler.map(|n| d.revealed.contains(&(msg, n)));
            (hit_ok, spoiler.is_none() || shown0 != shown1)
        };
        done += 1;
        per_case[case_ix].1 += 1;
        spoilers += usize::from(spoiler.is_some());
        if got == Some(want) && hit_ok && flipped {
            ok += 1;
            per_case[case_ix].0 += 1;
            wrapped_rows += usize::from(row > 0);
            flips += usize::from(spoiler.is_some());
        } else {
            fails.push(format!(
                "{case:?} msg {msg} bloc {block} fraction {frac:.2} attendu {want} reçu {got:?} hits_ok={hit_ok} spoiler_bascule={flipped}"
            ));
        }
    }
    let cases: Vec<String> = ClickCase::ALL
        .iter()
        .zip(per_case)
        .map(|(c, (g, n))| format!("{c:?}={g}/{n}"))
        .collect();
    println!(
        "a.clics bons={ok}/{done} par_cas={cases:?} sur_rangee_repliee={wrapped_rows} spoilers_bascules={flips}/{spoilers} essais={tries} echecs={fails:?}"
    );
    Ok(())
}

async fn jumps(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    count: usize,
    seed: u64,
) -> anyhow::Result<()> {
    let mut rng = Rng::new(seed ^ 0x5A07);
    let mut ok = 0;
    let mut delays = Vec::new();
    let mut fails = Vec::new();
    for _ in 0..20 {
        let first = this.update(cx, |t, _| t.first)?;
        let msg = first + rng.below(count - first);
        let t0 = Instant::now();
        this.update(cx, |t, cx| t.jump(msg, cx))?;
        if let Some(ms) = paint_after(probe, cx, t0).await {
            delays.push(ms);
        }
        frames(probe, cx, 2).await;
        let (placed, frame, viewport) = this.update(cx, |t, _| {
            let d = t.data.borrow();
            (d.placed.get(&msg).copied(), d.frame, t.viewport.get())
        })?;
        let visible = placed.is_some_and(|(f, b)| {
            let fresh = f == frame;
            let fits = b.size.height <= viewport.size.height;
            let top_in = b.top() >= viewport.top() - px(0.5) && b.top() < viewport.bottom();
            fresh && top_in && (!fits || b.bottom() <= viewport.bottom() + px(0.5))
        });
        if visible {
            ok += 1;
        } else {
            fails.push(format!(
                "msg {msg} : {placed:?} fenetre {viewport:?} image {frame}"
            ));
        }
    }
    println!(
        "d.sauts visibles={ok}/20 saut_vers_dessin_ms {} echecs={fails:?}",
        summary(&delays)
    );
    Ok(())
}

/// Capture de la fenêtre du prototype seule, sans clic ni mise au premier
/// plan : numéro de fenêtre lu par `winid.swift`, puis `screencapture -l`.
fn shot(path: &std::path::Path) {
    let script = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/examples/chat_text/winid.swift"
    );
    let out = Command::new("swift")
        .arg(script)
        .arg(std::process::id().to_string())
        .output();
    let id = out.ok().and_then(|o| {
        String::from_utf8_lossy(&o.stdout)
            .split_whitespace()
            .next()
            .map(str::to_string)
    });
    match id {
        Some(id) => {
            let status = Command::new("screencapture")
                .args(["-x", "-o", "-l", &id])
                .arg(path)
                .status();
            println!("capture fenetre={id} {} : {status:?}", path.display());
        }
        None => println!("capture impossible : numéro de fenêtre introuvable"),
    }
}

async fn composer_tests(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    args: &crate::Args,
) -> anyhow::Result<()> {
    let lines = doc::draft(2000, 40, args.seed);
    let composer = this.update(cx, |t, _| t.composer.clone())?;
    let lines2 = lines.clone();
    cx.update(|window, cx| {
        composer.update(cx, |c, cx| {
            c.set_lines(&lines2);
            window.focus(&c.focus);
            cx.notify();
        })
    })?;
    frames(probe, cx, 3).await;
    let (chars, rows, wrapped) = composer.update(cx, |c, _| {
        let rows = c.visuals.len();
        let wrapped = c.visuals.iter().filter(|v| !v.last).count();
        (c.field.text().chars().count(), rows, wrapped)
    })?;
    println!(
        "b.brouillon caracteres={chars} lignes_ecrites={} lignes_visuelles={rows} lignes_repliees={wrapped}",
        lines.len()
    );

    // Frappe → dessin : 100 touches au milieu du brouillon, un effacement
    // puis la lettre effacée retapée. Le brouillon est à la limite de 2000
    // caractères : une lettre ajoutée d'abord serait refusée.
    let removed = composer.update(cx, |c, cx| {
        let text = c.field.text().to_string();
        let mid = text
            .match_indices(LS)
            .nth(19)
            .map_or(0, |(i, _)| i + LS.len_utf8());
        let at = mid
            + text[mid..]
                .chars()
                .take(3)
                .map(char::len_utf8)
                .sum::<usize>();
        let removed = text[..at].chars().next_back().unwrap_or('e').to_string();
        c.edit(|f| f.move_to(at));
        cx.notify();
        removed
    })?;
    frames(probe, cx, 2).await;
    let mut lat = Vec::new();
    for k in 0..100 {
        let t0 = Instant::now();
        composer.update(cx, |c, cx| {
            if k % 2 == 0 {
                c.edit(|f| f.backspace());
            } else {
                c.edit(|f| f.replace(None, &removed));
            }
            cx.notify();
        })?;
        if let Some(ms) = paint_after(probe, cx, t0).await {
            lat.push(ms);
        }
        sleep(cx, 25).await;
    }
    let intact = composer.update(cx, |c, _| c.field.text() == lines.join(&LS.to_string()))?;
    println!(
        "b.frappe_vers_dessin_ms {} brouillon_intact_apres_frappe={intact}",
        summary(&lat)
    );

    composer_clicks(&composer, probe, cx, &lines, args.seed).await?;
    arrows(&composer, probe, cx, args.seed).await?;
    Ok(())
}

/// Endroit visé par un clic dans la saisie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Aim {
    /// Moitié gauche d'un caractère d'une première rangée : curseur avant.
    Left,
    /// Moitié droite : curseur après.
    Right,
    /// Moitié gauche, sur la suite d'une ligne repliée.
    LeftWrapped,
    /// Moitié droite, sur la suite d'une ligne repliée.
    RightWrapped,
    /// Au-delà de la fin d'une ligne écrite : curseur en fin de ligne.
    PastEnd,
    /// Ligne vide : curseur au début de la ligne.
    Empty,
}

impl Aim {
    const ALL: [Self; 6] = [
        Self::Left,
        Self::Right,
        Self::LeftWrapped,
        Self::RightWrapped,
        Self::PastEnd,
        Self::Empty,
    ];
}

/// Clic prévu : ligne écrite, point dans la ligne (repère de la ligne,
/// lu sur la mise en page de GPUI), indice attendu dans le contenu.
struct Planned {
    para: usize,
    at: Point<Pixels>,
    expected: usize,
}

/// Prévoit un clic. L'indice attendu vient du brouillon (`lines`, chaînes
/// d'origine) et du caractère visé ; le point vient de
/// `WrappedLineLayout::position_for_index` de GPUI. Rien ne passe par
/// `composer::index_at` ni `position_of`.
fn plan_click(
    c: &composer::Composer,
    lines: &[String],
    aim: Aim,
    rng: &mut Rng,
) -> Option<Planned> {
    let lh = c.line_height;
    let start = |p: usize| -> usize { lines[..p].iter().map(|l| l.len() + LS.len_utf8()).sum() };
    let rows = |p: usize| c.lines[p].wrap_boundaries.len() + 1;
    let pos = |p: usize, i: usize| c.lines[p].position_for_index(i, lh);
    match aim {
        Aim::Empty => {
            let p = doc::EMPTY_LINE;
            lines[p].is_empty().then(|| Planned {
                para: p,
                at: point(px(rng.below(300) as f32), lh / 2.),
                expected: start(p),
            })
        }
        Aim::PastEnd => {
            // Au-delà de la fin, mais dans la saisie : lignes dont la
            // dernière rangée laisse au moins 10 points libres.
            let width = c.bounds.map_or(px(0.), |b| b.right() - c.origin.x);
            let room = |p: usize| pos(p, lines[p].len()).map(|e| width - e.x);
            let ps: Vec<usize> = (0..lines.len())
                .filter(|&p| !lines[p].is_empty() && room(p).is_some_and(|r| r > px(10.)))
                .collect();
            let p = ps[rng.below(ps.len())];
            let end = pos(p, lines[p].len())?;
            let free = f32::from(width - end.x) - 7.;
            let x = end.x + px(5. + (rng.below(1000) as f32 / 1000.) * free.min(50.));
            Some(Planned {
                para: p,
                at: point(x, end.y + lh / 2.),
                expected: start(p) + lines[p].len(),
            })
        }
        _ => {
            let wrapped = matches!(aim, Aim::LeftWrapped | Aim::RightWrapped);
            let right = matches!(aim, Aim::Right | Aim::RightWrapped);
            let ps: Vec<usize> = (0..lines.len())
                .filter(|&p| !lines[p].is_empty() && (!wrapped || rows(p) > 1))
                .collect();
            let p = ps[rng.below(ps.len())];
            let text = &lines[p];
            let layout = &c.lines[p];
            let breaks: Vec<usize> = layout
                .wrap_boundaries
                .iter()
                .map(|b| layout.unwrapped_layout.runs[b.run_ix].glyphs[b.glyph_ix].index)
                .collect();
            // Caractères candidats : rangée voulue ; à droite, pas le dernier
            // caractère d'une rangée repliée (l'espace où GPUI replie).
            let mut cands = Vec::new();
            for (i, ch) in text.char_indices() {
                let next = i + ch.len_utf8();
                let (a, b) = (pos(p, i)?, pos(p, next)?);
                let (x0, y) = if (b.y - a.y).abs() < px(0.5) {
                    (a.x, a.y)
                } else {
                    (px(0.), b.y)
                };
                let row = (y / lh) as usize;
                let row_end = breaks.contains(&next);
                if (row > 0) == wrapped && !(right && row_end) && b.x > x0 {
                    cands.push((i, next, x0, b.x, y));
                }
            }
            if cands.is_empty() {
                return None;
            }
            let (i, next, x0, x1, y) = cands[rng.below(cands.len())];
            let frac = if right {
                0.6 + 0.3 * (rng.below(1000) as f32 / 1000.0)
            } else {
                0.1 + 0.3 * (rng.below(1000) as f32 / 1000.0)
            };
            Some(Planned {
                para: p,
                at: point(x0 + (x1 - x0) * frac, y + lh / 2.),
                expected: start(p) + if right { next } else { i },
            })
        }
    }
}

/// Clics programmés dans la saisie, par `Composer::mouse_down` (le
/// gestionnaire de l'élément) avec un `MouseDownEvent` construit.
async fn composer_clicks(
    composer: &gpui::Entity<composer::Composer>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    lines: &[String],
    seed: u64,
) -> anyhow::Result<()> {
    const CLICKS: usize = 60;
    let same = composer.update(cx, |c, _| {
        c.lines.len() == lines.len() && c.lines.iter().zip(lines).all(|(l, s)| l.len() == s.len())
    })?;
    let mut rng = Rng::new(seed ^ 0xB0B);
    let mut per_aim = [(0usize, 0usize); 6];
    let mut fails = Vec::new();
    for k in 0..CLICKS {
        let aim_ix = k % Aim::ALL.len();
        let aim = Aim::ALL[aim_ix];
        let Some(plan) = composer.update(cx, |c, _| plan_click(c, lines, aim, &mut rng))? else {
            fails.push(format!("{aim:?} : aucun caractère candidat"));
            continue;
        };
        // Ordonnée de la ligne écrite dans le texte, puis défilement de la
        // saisie pour la montrer.
        let y = composer.update(cx, |c, cx| {
            let rows: usize = c.lines[..plan.para]
                .iter()
                .map(|l| l.wrap_boundaries.len() + 1)
                .sum();
            let y = c.line_height * rows as f32 + plan.at.y;
            c.scroll_y = (y - c.line_height * 3.).max(px(0.));
            c.autoscroll = false;
            cx.notify();
            y
        })?;
        frames(probe, cx, 2).await;
        let (at, inside) = composer.update(cx, |c, _| {
            let at = c.origin + point(plan.at.x, y);
            (at, c.bounds.is_some_and(|b| b.contains(&at)))
        })?;
        let event = gpui::MouseDownEvent {
            button: gpui::MouseButton::Left,
            position: at,
            modifiers: gpui::Modifiers::default(),
            click_count: 1,
            first_mouse: false,
        };
        cx.update(|window, cx| composer.update(cx, |c, cx| c.mouse_down(&event, window, cx)))?;
        frames(probe, cx, 1).await;
        let (cursor, empty) = composer.update(cx, |c, _| {
            (c.field.cursor(), c.field.selection().is_empty())
        })?;
        per_aim[aim_ix].1 += 1;
        if cursor == plan.expected && empty && inside {
            per_aim[aim_ix].0 += 1;
        } else {
            fails.push(format!(
                "{aim:?} ligne {} attendu {} reçu {cursor} dans_la_saisie={inside}",
                plan.para, plan.expected
            ));
        }
    }
    let ok: usize = per_aim.iter().map(|p| p.0).sum();
    let done: usize = per_aim.iter().map(|p| p.1).sum();
    let aims: Vec<String> = Aim::ALL
        .iter()
        .zip(per_aim)
        .map(|(a, (g, n))| format!("{a:?}={g}/{n}"))
        .collect();
    println!(
        "b.clics bons={ok}/{done} par_cas={aims:?} lignes_identiques_au_brouillon={same} echecs={fails:?}"
    );
    Ok(())
}

/// Flèches haut et bas, et sélection sur plusieurs lignes : la ligne
/// visuelle change d'une seule, l'abscisse reste à moins d'un caractère.
async fn arrows(
    composer: &gpui::Entity<crate::composer::Composer>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    seed: u64,
) -> anyhow::Result<()> {
    let mut rng = Rng::new(seed ^ 0xA770);
    let (mut ok, mut sel_ok, mut fails) = (0, 0, Vec::new());
    for k in 0..30 {
        let dir = if k % 2 == 0 { 1 } else { -1 };
        let before = composer.update(cx, |c, cx| {
            let n = c.visuals.len();
            let row = 1 + rng.below(n - 2);
            let v = c.visuals[row].clone();
            let d = v.range.start + (v.range.len() / 2).min(v.range.len().saturating_sub(1));
            let display = c.display_text();
            let d = (0..=d)
                .rev()
                .find(|&i| display.is_char_boundary(i))
                .unwrap_or(0);
            let off = c.content_offset(d);
            c.edit(|f| f.move_to(off));
            cx.notify();
            row
        })?;
        frames(probe, cx, 2).await;
        let x0 = composer.update(cx, |c, _| c.point_for_index(c.field.cursor()).x)?;
        composer.update(cx, |c, cx| {
            c.vertical(dir, false);
            cx.notify();
        })?;
        frames(probe, cx, 2).await;
        let (row1, x1, row_len_x) = composer.update(cx, |c, _| {
            let d = c.to_display(c.field.cursor());
            let row = composer::visual_of(&c.visuals, d);
            let v = &c.visuals[row];
            let end_x = composer::position_of(&c.lines, &c.visuals, v.range.end).x;
            (
                row,
                c.point_for_index(c.field.cursor()).x - c.origin.x,
                end_x,
            )
        })?;
        let x0 = x0 - composer.update(cx, |c, _| c.origin.x)?;
        let row_ok = row1 as i32 == before as i32 + dir;
        // Abscisse : à moins de 12 points (un caractère large), ou fin d'une
        // ligne plus courte.
        let x_ok =
            (x1 - x0).abs() < px(12.) || (x0 > row_len_x && (x1 - row_len_x).abs() < px(12.));
        if row_ok && x_ok {
            ok += 1;
        } else {
            fails.push(format!("de {before} ({x0:?}) vers {row1} ({x1:?})"));
        }
        // Sélection : Maj+bas trois fois depuis le même point.
        if dir == 1 {
            let (start, rows) = composer.update(cx, |c, cx| {
                let s = c.field.cursor();
                c.vertical(-1, false);
                let s2 = c.field.cursor();
                for _ in 0..3 {
                    c.vertical(1, true);
                }
                cx.notify();
                let _ = s;
                (s2, 3)
            })?;
            frames(probe, cx, 2).await;
            let good = composer.update(cx, |c, _| {
                let sel = c.field.selection();
                let r0 = composer::visual_of(&c.visuals, c.to_display(sel.start));
                let r1 = composer::visual_of(&c.visuals, c.to_display(sel.end));
                sel.start == start && r1 == (r0 + rows).min(c.visuals.len() - 1)
            })?;
            if good {
                sel_ok += 1;
            }
        }
    }
    println!("b.fleches bonnes={ok}/30 selection_3_lignes={sel_ok}/15 echecs={fails:?}");
    Ok(())
}

async fn picker_tests(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<()> {
    sleep(cx, 500).await;
    let mut opens = Vec::new();
    for i in 0..3 {
        let t0 = Instant::now();
        this.update(cx, |t, cx| t.toggle_picker(cx))?;
        if let Some(ms) = paint_after(probe, cx, t0).await {
            opens.push(ms);
        }
        frames(probe, cx, 2).await;
        if i < 2 {
            this.update(cx, |t, cx| t.toggle_picker(cx))?;
            frames(probe, cx, 2).await;
        }
    }
    let picker = this
        .update(cx, |t, _| t.picker.clone())?
        .ok_or_else(|| anyhow!("sélecteur fermé"))?;
    let (total, rows) = picker.update(cx, |p, _| (p.total(), p.rows()))?;
    println!(
        "c.ouverture_ms premiere={:.2} suivantes={:?} emojis_table={total} rangees={rows}",
        opens.first().copied().unwrap_or(f64::NAN),
        opens
            .iter()
            .skip(1)
            .map(|v| format!("{v:.2}"))
            .collect::<Vec<_>>()
    );

    // Frappe dans la recherche : « smile » puis cinq effacements, 5 fois.
    let mut lat = Vec::new();
    let mut results = Vec::new();
    for _ in 0..5 {
        for ch in ["s", "m", "i", "l", "e"] {
            let t0 = Instant::now();
            picker.update(cx, |p, cx| p.type_text(ch, cx))?;
            if let Some(ms) = paint_after(probe, cx, t0).await {
                lat.push(ms);
            }
            sleep(cx, 25).await;
        }
        results.push(picker.update(cx, |p, _| p.shown.len())?);
        for _ in 0..5 {
            let t0 = Instant::now();
            picker.update(cx, |p, cx| p.backspace(cx))?;
            if let Some(ms) = paint_after(probe, cx, t0).await {
                lat.push(ms);
            }
            sleep(cx, 25).await;
        }
    }
    println!(
        "c.frappe_vers_dessin_ms {} resultats_smile={:?}",
        summary(&lat),
        results.first()
    );

    Ok(())
}
