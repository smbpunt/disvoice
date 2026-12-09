//! Dessin d'un message : chaque bloc devient un `StyledText::with_runs`
//! (une police et un style par plage), enveloppé dans un `InteractiveText`
//! dont les plages cliquables sont les liens et les spoilers.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Font, FontFeatures, FontStyle, FontWeight, Hsla, InteractiveText,
    IntoElement, ParentElement as _, Pixels, SharedString, StrikethroughStyle, Styled as _,
    StyledText, TextLayout, TextRun, UnderlineStyle, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

use crate::doc::{Block, Message, Span};
use crate::{Fonts, Palette};

/// Cible d'une plage cliquable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Link(String),
    /// Spoiler `n` du message.
    Spoiler(usize),
}

/// Clic reçu par un `InteractiveText` : message, bloc, rang de la plage.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    pub msg: usize,
    pub block: usize,
    pub range: usize,
}

/// État partagé du fil, lu par le dessin de chaque message.
pub struct ThreadData {
    pub messages: Vec<Message>,
    pub palette: Palette,
    pub fonts: Fonts,
    /// Spoilers révélés : (message, rang du spoiler dans le message).
    pub revealed: HashSet<(usize, usize)>,
    /// Message mis en évidence après un saut.
    pub highlight: Option<usize>,
    /// Mise en page de chaque bloc dessiné, pour les clics programmés.
    pub layouts: HashMap<(usize, usize), BlockLayout>,
    /// Mises en page faites par `render`, pas encore mises en place : `list`
    /// rend des éléments pour les mesurer sans les mettre en place, et une
    /// `TextLayout` jamais mise en place fait paniquer ses méthodes.
    pub pending: HashMap<(usize, usize), BlockLayout>,
    /// Place de chaque message au dernier dessin, avec le numéro d'image.
    pub placed: HashMap<usize, (u64, Bounds<Pixels>)>,
    /// Clics reçus, dans l'ordre.
    pub hits: Vec<Hit>,
    /// Numéro de l'image en cours.
    pub frame: u64,
}

pub type Shared = Rc<RefCell<ThreadData>>;

/// Mise en page d'un bloc et ses plages cliquables.
pub type BlockLayout = (TextLayout, Vec<(Range<usize>, Target)>);

/// Texte et styles d'un paragraphe, plus ses plages cliquables.
struct Built {
    text: String,
    runs: Vec<TextRun>,
    targets: Vec<(Range<usize>, Target)>,
}

fn font(family: &SharedString, weight: FontWeight, style: FontStyle) -> Font {
    Font {
        family: family.clone(),
        features: FontFeatures::default(),
        fallbacks: None,
        weight,
        style,
    }
}

fn run(len: usize, font: Font, color: Hsla) -> TextRun {
    TextRun {
        len,
        font,
        color,
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

/// Construit le texte et les plages d'un paragraphe ; `spoiler` compte les
/// spoilers du message déjà vus (pour leur rang).
fn build(
    spans: &[Span],
    p: &Palette,
    fonts: &Fonts,
    revealed: &dyn Fn(usize) -> bool,
    spoiler: &mut usize,
) -> Built {
    let mut out = Built {
        text: String::new(),
        runs: Vec::new(),
        targets: Vec::new(),
    };
    for span in spans {
        let start = out.text.len();
        let mut r = match span {
            Span::Text {
                text,
                bold,
                italic,
                strike,
            } => {
                out.text.push_str(text);
                let weight = if *bold {
                    FontWeight::SEMIBOLD
                } else {
                    FontWeight::NORMAL
                };
                let (family, style) = if *italic {
                    (&fonts.italic_family, FontStyle::Italic)
                } else {
                    (&fonts.body, FontStyle::Normal)
                };
                let mut r = run(text.len(), font(family, weight, style), p.text);
                if *strike {
                    r.strikethrough = Some(StrikethroughStyle {
                        thickness: px(1.),
                        color: Some(p.text),
                    });
                }
                r
            }
            Span::Code(code) => {
                out.text.push_str(code);
                let mut r = run(
                    code.len(),
                    font(&fonts.mono, FontWeight::NORMAL, FontStyle::Normal),
                    p.code_text,
                );
                r.background_color = Some(p.code_bg);
                r
            }
            Span::Link(url) => {
                out.text.push_str(url);
                out.targets
                    .push((start..out.text.len(), Target::Link(url.clone())));
                let mut r = run(
                    url.len(),
                    font(&fonts.body, FontWeight::NORMAL, FontStyle::Normal),
                    p.link,
                );
                r.underline = Some(UnderlineStyle {
                    thickness: px(1.),
                    color: Some(p.link),
                    wavy: false,
                });
                r
            }
            Span::Mention(name) => {
                out.text.push_str(name);
                let mut r = run(
                    name.len(),
                    font(&fonts.body, FontWeight::MEDIUM, FontStyle::Normal),
                    p.mention_fg,
                );
                r.background_color = Some(p.mention_bg);
                r
            }
            Span::Spoiler(text) => {
                out.text.push_str(text);
                let n = *spoiler;
                *spoiler += 1;
                out.targets
                    .push((start..out.text.len(), Target::Spoiler(n)));
                let shown = revealed(n);
                let mut r = run(
                    text.len(),
                    font(&fonts.body, FontWeight::NORMAL, FontStyle::Normal),
                    if shown { p.text } else { p.spoiler },
                );
                r.background_color = Some(if shown { p.spoiler_open } else { p.spoiler });
                r
            }
        };
        r.len = out.text.len() - start;
        out.runs.push(r);
    }
    out
}

/// Paragraphe interactif : liens et spoilers cliquables.
fn para(
    data: &Shared,
    msg: usize,
    block: usize,
    spans: &[Span],
    spoiler: &mut usize,
) -> AnyElement {
    let built = {
        let d = data.borrow();
        let revealed = |n| d.revealed.contains(&(msg, n));
        build(spans, &d.palette, &d.fonts, &revealed, spoiler)
    };
    let styled = StyledText::new(built.text).with_runs(built.runs);
    let ranges: Vec<Range<usize>> = built.targets.iter().map(|(r, _)| r.clone()).collect();
    data.borrow_mut().pending.insert(
        (msg, block),
        (styled.layout().clone(), built.targets.clone()),
    );
    let targets = built.targets;
    let data = data.clone();
    InteractiveText::new(("b", msg * 1000 + block), styled)
        .on_click(ranges, move |range, window, _cx| {
            apply_click(&data, msg, block, range, &targets);
            window.refresh();
        })
        .into_any_element()
}

/// Effet d'un clic sur la plage `range` d'un bloc : noté, et le spoiler
/// bascule. Appelé par `on_click` et par les clics programmés.
pub fn apply_click(
    data: &Shared,
    msg: usize,
    block: usize,
    range: usize,
    targets: &[(Range<usize>, Target)],
) {
    let mut d = data.borrow_mut();
    d.hits.push(Hit { msg, block, range });
    match &targets[range].1 {
        // Le prototype n'ouvre pas le navigateur : il note le clic.
        Target::Link(_) => {}
        Target::Spoiler(n) => {
            if !d.revealed.remove(&(msg, *n)) {
                d.revealed.insert((msg, *n));
            }
        }
    }
}

/// Dessin d'un message du fil.
pub fn message(data: &Shared, ix: usize) -> AnyElement {
    let (p, fonts, msg, highlighted) = {
        let d = data.borrow();
        (
            d.palette.clone(),
            d.fonts.clone(),
            d.messages[ix].clone(),
            d.highlight == Some(ix),
        )
    };
    let mut spoiler = 0;
    let mut blocks: Vec<AnyElement> = Vec::new();
    for (bi, block) in msg.blocks.iter().enumerate() {
        let el = match block {
            Block::Para(spans) => para(data, ix, bi, spans, &mut spoiler),
            Block::Quote(spans) => div()
                .border_l_4()
                .border_color(p.quote_bar)
                .pl(px(10.))
                .text_color(p.muted)
                .child(para(data, ix, bi, spans, &mut spoiler))
                .into_any_element(),
            Block::Code(code) => div()
                .bg(p.code_bg)
                .rounded(px(6.))
                .p(px(8.))
                .font_family(fonts.mono.clone())
                .text_color(p.code_text)
                .child(SharedString::from(code.clone()))
                .into_any_element(),
            Block::List(items) => div()
                .flex()
                .flex_col()
                .children(items.iter().enumerate().map(|(k, item)| {
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(div().text_color(p.muted).child("•"))
                        .child(para(data, ix, bi * 4 + 32 + k, item, &mut spoiler))
                }))
                .into_any_element(),
        };
        blocks.push(el);
    }
    let place = data.clone();
    let cover = data.clone();
    div()
        .relative()
        .flex()
        .flex_col()
        .gap(px(4.))
        .px(px(24.))
        .py(px(8.))
        .when(highlighted, |d| d.bg(p.highlight))
        .child(
            div()
                .flex()
                .gap(px(8.))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(msg.author),
                )
                .child(div().text_color(p.muted).child(msg.time.clone()))
                .child(div().text_color(p.muted).child(format!("#{ix}"))),
        )
        .children(blocks)
        .child(
            canvas(
                move |bounds, _: &mut Window, _: &mut App| {
                    let mut d = place.borrow_mut();
                    let frame = d.frame;
                    d.placed.insert(ix, (frame, bounds));
                    // Les paragraphes du message, enfants précédents, sont mis
                    // en place : leurs mises en page deviennent utilisables.
                    let keys: Vec<_> = d.pending.keys().filter(|k| k.0 == ix).copied().collect();
                    for k in keys {
                        if let Some(v) = d.pending.remove(&k) {
                            d.layouts.insert(k, v);
                        }
                    }
                },
                move |_, _, window: &mut Window, _: &mut App| {
                    // Spoilers masqués : un rectangle opaque par-dessus. Le fond
                    // de la couleur du texte ne cache pas les emojis en couleur.
                    let d = cover.borrow();
                    for ((m, _), (layout, targets)) in d.layouts.iter() {
                        if *m != ix {
                            continue;
                        }
                        for (range, target) in targets {
                            let Target::Spoiler(n) = target else { continue };
                            if d.revealed.contains(&(ix, *n)) {
                                continue;
                            }
                            for rect in range_rects(layout, range.clone()) {
                                window.paint_quad(gpui::fill(rect, d.palette.spoiler));
                            }
                        }
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
        .into_any_element()
}

/// Rectangles (un par ligne visuelle) d'une plage d'un paragraphe mis en
/// place.
fn range_rects(layout: &TextLayout, range: Range<usize>) -> Vec<Bounds<Pixels>> {
    let Some(wrapped) = layout.line_layout_for_index(0) else {
        return Vec::new();
    };
    let lh = layout.line_height();
    let origin = layout.bounds().origin;
    let lines = [wrapped];
    let visuals = crate::composer::visual_lines(&lines, lh);
    let mut out = Vec::new();
    for v in &visuals {
        let a = range.start.max(v.range.start);
        let b = range.end.min(v.range.end);
        if a >= b {
            continue;
        }
        let xa = lines[0].unwrapped_layout.x_for_index(a) - v.start_x;
        let xb = lines[0].unwrapped_layout.x_for_index(b) - v.start_x;
        out.push(Bounds::from_corners(
            gpui::point(origin.x + xa, origin.y + v.y),
            gpui::point(origin.x + xb, origin.y + v.y + lh),
        ));
    }
    out
}
