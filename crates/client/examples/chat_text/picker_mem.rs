//! Mémoire du sélecteur d'emojis, un cas par processus (essai c).
//!
//! La mémoire est le RSS du processus (`ps`), lu 1,5 s après le dernier
//! dessin. « Ajout » : écart avec le RSS lu juste avant l'ouverture.

use std::collections::HashSet;
use std::rc::Rc;

use anyhow::anyhow;
use gpui::{AsyncWindowContext, Entity, WeakEntity};

use crate::measure::{frames, mb, rss_kb, sleep};
use crate::picker::Picker;
use crate::{PickerCase, Probe, Proto};

/// Fait défiler toute la grille montrée, 8 rangées par pas (une page), et
/// note les emojis passés à l'écran.
async fn browse(
    picker: &Entity<Picker>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    seen: &mut HashSet<&'static str>,
) -> anyhow::Result<()> {
    let rows = picker.update(cx, |p, _| {
        seen.extend(p.shown.iter().copied());
        p.rows()
    })?;
    for row in (0..rows).step_by(8) {
        picker.update(cx, |p, cx| {
            p.scroll.scroll_to_item(row, gpui::ScrollStrategy::Top);
            cx.notify();
        })?;
        frames(probe, cx, 1).await;
        sleep(cx, 20).await;
    }
    Ok(())
}

/// Toutes les catégories, l'une après l'autre, chacune parcourue.
async fn all_groups(
    picker: &Entity<Picker>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    seen: &mut HashSet<&'static str>,
) -> anyhow::Result<()> {
    let groups = picker.update(cx, |p, _| p.groups())?;
    for g in 0..groups {
        picker.update(cx, |p, cx| {
            p.set_group(g);
            cx.notify();
        })?;
        frames(probe, cx, 1).await;
        browse(picker, probe, cx, seen).await?;
    }
    Ok(())
}

async fn open(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
) -> anyhow::Result<Entity<Picker>> {
    this.update(cx, |t, cx| t.toggle_picker(cx))?;
    frames(probe, cx, 2).await;
    this.update(cx, |t, _| t.picker.clone())?
        .ok_or_else(|| anyhow!("sélecteur fermé"))
}

async fn report(cx: &AsyncWindowContext, label: &str, rss0: i64, seen: usize) {
    sleep(cx, 1500).await;
    let now = rss_kb() as i64;
    println!(
        "c.memoire {label} emojis_distincts_montres={seen} rss={} ajout={}",
        mb(now),
        mb(now - rss0)
    );
}

pub async fn run(
    this: &WeakEntity<Proto>,
    probe: &Rc<Probe>,
    cx: &mut AsyncWindowContext,
    case: PickerCase,
) -> anyhow::Result<()> {
    sleep(cx, 500).await;
    let rss0 = rss_kb() as i64;
    let size = std::env::var("EMOJI_SIZE").unwrap_or_else(|_| "24".into());
    println!("c.cas {case:?} taille_emoji={size} rss_avant={}", mb(rss0));
    let picker = open(this, probe, cx).await?;
    let mut seen = HashSet::new();
    match case {
        PickerCase::Largest => {
            let (group, count) = picker.update(cx, |p, cx| {
                let best = p.largest_group();
                p.set_group(best.0);
                cx.notify();
                best
            })?;
            frames(probe, cx, 1).await;
            browse(&picker, probe, cx, &mut seen).await?;
            report(
                cx,
                &format!("plus_grande_categorie={group} ({count})"),
                rss0,
                seen.len(),
            )
            .await;
        }
        PickerCase::Search => {
            for q in [
                "smile", "heart", "cat", "flag", "hand", "face", "food", "car", "star", "moon",
            ] {
                picker.update(cx, |p, cx| {
                    p.query.select_all();
                    p.query.replace(None, q);
                    p.filter();
                    cx.notify();
                })?;
                frames(probe, cx, 1).await;
                browse(&picker, probe, cx, &mut seen).await?;
            }
            report(cx, "apres_10_recherches", rss0, seen.len()).await;
        }
        PickerCase::All => {
            all_groups(&picker, probe, cx, &mut seen).await?;
            report(cx, "toutes_categories", rss0, seen.len()).await;
        }
        PickerCase::Reopen => {
            all_groups(&picker, probe, cx, &mut seen).await?;
            report(cx, "toutes_categories", rss0, seen.len()).await;
            // Vue détruite : la dernière référence au `Picker` tombe.
            drop(picker);
            this.update(cx, |t, cx| t.toggle_picker(cx))?;
            frames(probe, cx, 2).await;
            report(cx, "ferme_1_5s", rss0, seen.len()).await;
            sleep(cx, 28_500).await;
            report(cx, "ferme_30s", rss0, seen.len()).await;
            sleep(cx, 28_500).await;
            report(cx, "ferme_60s", rss0, seen.len()).await;
            // Vue recréée : une entité neuve, toutes les catégories de nouveau.
            let picker = open(this, probe, cx).await?;
            report(cx, "rouvert", rss0, seen.len()).await;
            all_groups(&picker, probe, cx, &mut seen).await?;
            report(cx, "rouvert_toutes_categories", rss0, seen.len()).await;
        }
    }
    Ok(())
}
