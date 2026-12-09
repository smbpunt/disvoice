//! Texte d'un message mis en forme (F190 à F202), tel que le modèle l'a
//! préparé : chaque bloc devient un `StyledText` (une police et un style
//! par morceau) dans un `InteractiveText` dont les plages cliquables sont
//! les liens et les spoilers masqués. Rien n'est décidé ici : un lien
//! ouvre le texte même de son morceau, un spoiler masqué envoie l'action
//! que le modèle lui a donnée.

use std::ops::Range;

use disvoice_client_core::app::{
    Emphasis, Intent, Look, MessageId, RichBlock, RichLine, RichText, Run,
};
use gpui::{
    AnyElement, Div, ElementId, FontStyle, Hsla, InteractiveText, IntoElement as _,
    ParentElement as _, SharedString, StrikethroughStyle, Styled as _, StyledText, TextRun,
    UnderlineStyle, div, font,
};

use crate::intents::Intents;
use crate::theme::Theme;

/// Puce d'une liste.
const BULLET: &str = "\u{2022}";

/// Effet d'un clic sur une plage.
enum Target {
    /// Ouvre cette adresse, le texte affiché du lien (F202).
    Open(SharedString),
    /// Action du modèle (spoiler révélé).
    Send(Intent),
}

/// Texte d'un message, bloc par bloc.
pub(crate) fn render(message: MessageId, text: &RichText, t: &Theme, intents: &Intents) -> Div {
    let place = |block: usize, item: usize| {
        ElementId::Name(SharedString::from(format!("{message}-{block}-{item}")))
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .children(text.blocks.iter().enumerate().map(|(index, block)| {
            let id = |item: usize| place(index, item);
            match block {
                RichBlock::Paragraph(lines) => {
                    styled(id(0), lines, t.color.body, t, intents).into_any_element()
                }
                RichBlock::Code(code) => code_block(code, t).into_any_element(),
                RichBlock::Quote(lines) => div()
                    .border_l(t.size.border_thick)
                    .border_color(t.color.border_strong)
                    .pl(t.space.md)
                    .child(styled(id(0), lines, t.color.secondary, t, intents))
                    .into_any_element(),
                RichBlock::BulletList(lines) => list(
                    lines
                        .iter()
                        .enumerate()
                        .map(|(item, line)| (SharedString::from(BULLET), id(item), line)),
                    t,
                    intents,
                ),
                RichBlock::NumberedList(items) => list(
                    items.iter().enumerate().map(|(item, numbered)| {
                        let number = SharedString::from(format!("{}.", numbered.number));
                        (number, id(item), &numbered.line)
                    }),
                    t,
                    intents,
                ),
            }
        }))
}

/// Liste : la marque (puce ou numéro tel qu'écrit), puis la ligne.
fn list<'a>(
    items: impl Iterator<Item = (SharedString, ElementId, &'a RichLine)>,
    t: &Theme,
    intents: &Intents,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .children(items.map(|(mark, id, line)| {
            div()
                .flex()
                .gap(t.space.md)
                .pl(t.space.xs)
                .child(div().flex_none().text_color(t.color.muted).child(mark))
                .child(div().flex_1().min_w_0().child(styled(
                    id,
                    std::slice::from_ref(line),
                    t.color.body,
                    t,
                    intents,
                )))
        }))
        .into_any_element()
}

/// Bloc de code (F192) : tel quel, chasse fixe, fond distinct, sans
/// couleurs.
fn code_block(code: &str, t: &Theme) -> Div {
    div()
        .bg(t.color.code)
        .rounded(t.radius.sm)
        .px(t.space.md)
        .py(t.space.sm)
        .font_family(t.font.code)
        .text_color(t.color.body)
        .child(SharedString::from(code.to_owned()))
}

/// Lignes d'un bloc, jointes par des sauts de ligne, dans un seul texte ;
/// liens et spoilers masqués cliquables.
fn styled(
    id: ElementId,
    lines: &[RichLine],
    ink: Hsla,
    t: &Theme,
    intents: &Intents,
) -> AnyElement {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut targets: Vec<(Range<usize>, Target)> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if index > 0 {
            text.push('\n');
            runs.push(text_run(1, Emphasis::default(), ink, t));
        }
        for run in &line.runs {
            let start = text.len();
            text.push_str(&run.text);
            runs.push(style(run, ink, t));
            match &run.look {
                Look::Link(_) => targets.push((
                    start..text.len(),
                    Target::Open(SharedString::from(run.text.clone())),
                )),
                Look::Hidden(intent) => {
                    targets.push((start..text.len(), Target::Send(intent.clone())));
                }
                Look::Text(_) | Look::Mention(_) | Look::Code => {}
            }
        }
    }
    let styled = StyledText::new(text).with_runs(runs);
    if targets.is_empty() {
        return styled.into_any_element();
    }
    let ranges = targets.iter().map(|(range, _)| range.clone()).collect();
    let intents = intents.clone();
    InteractiveText::new(id, styled)
        .on_click(ranges, move |index, _, cx| match targets.get(index) {
            Some((_, Target::Open(url))) => cx.open_url(url),
            Some((_, Target::Send(intent))) => intents.send(intent.clone()),
            None => {}
        })
        .into_any_element()
}

/// Police et couleurs d'un morceau.
fn style(run: &Run, ink: Hsla, t: &Theme) -> TextRun {
    let len = run.text.len();
    let mut out = match &run.look {
        Look::Text(emphasis) => text_run(len, *emphasis, ink, t),
        Look::Mention(emphasis) => {
            let mut out = text_run(len, *emphasis, t.color.mention_ink, t);
            out.font.weight = t.weight.semibold;
            out.background_color = Some(t.color.mention_chip);
            out
        }
        Look::Code => {
            let mut out = text_run(len, Emphasis::default(), t.color.body, t);
            out.font.family = t.font.code.into();
            out.background_color = Some(t.color.code);
            out
        }
        Look::Link(emphasis) => {
            let mut out = text_run(len, *emphasis, t.color.link, t);
            out.underline = Some(UnderlineStyle {
                thickness: t.size.border,
                color: Some(t.color.link),
                wavy: false,
            });
            out
        }
        // Cache et fond de la même couleur : rien ne se lit.
        Look::Hidden(_) => {
            let mut out = text_run(len, Emphasis::default(), t.color.spoiler, t);
            out.background_color = Some(t.color.spoiler);
            out
        }
    };
    if run.in_spoiler && out.background_color.is_none() {
        out.background_color = Some(t.color.spoiler_open);
    }
    out
}

/// Texte de la police de l'interface, avec ses styles (F190).
fn text_run(len: usize, emphasis: Emphasis, color: Hsla, t: &Theme) -> TextRun {
    let mut face = font(t.font.ui);
    face.weight = if emphasis.bold {
        t.weight.semibold
    } else {
        t.weight.regular
    };
    if emphasis.italic {
        face.style = FontStyle::Italic;
    }
    TextRun {
        len,
        font: face,
        color,
        background_color: None,
        underline: None,
        strikethrough: emphasis.strike.then_some(StrikethroughStyle {
            thickness: t.size.border,
            color: Some(color),
        }),
    }
}
