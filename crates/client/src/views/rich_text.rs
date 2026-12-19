//! Text of a formatted message (F190 to F202), as the model
//! prepared it: each block becomes a `StyledText` (one font and style
//! per piece) in an `InteractiveText` whose clickable ranges are
//! the links, the hidden spoilers and the mentions of a member (F308).
//! Nothing is decided here: a link opens the very text of its piece, a
//! hidden spoiler sends the action the model gave it, a mention opens
//! the card the model gave it. Only the left button clicks: a right
//! click stays the message's menu (F226), a middle click does nothing.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use disvoice_client_core::app::{
    CardTarget, Emphasis, Intent, Look, MessageId, RichBlock, RichLine, RichText, Run,
};
use gpui::{
    AnyElement, App, Div, ElementId, FontStyle, Hsla, InteractiveElement as _, InteractiveText,
    IntoElement as _, MouseButton, MouseUpEvent, ParentElement as _, SharedString,
    StrikethroughStyle, Styled as _, StyledText, TextRun, UnderlineStyle, Window, div, font,
};

use crate::intents::Intents;
use crate::theme::Theme;

/// Bullet of a list.
const BULLET: &str = "\u{2022}";

/// Clickable ranges of a text and what each does.
type Targets = Vec<(Range<usize>, Target)>;

/// Effect of a click on a range.
enum Target {
    /// Opens this address, the displayed text of the link (F202).
    Open(SharedString),
    /// Model action (spoiler revealed).
    Send(Intent),
    /// Card of the mentioned member, opened near the click (F308).
    Card(CardTarget),
}

/// Button of the last release over a text that holds clickable ranges.
/// A range of an `InteractiveText` clicks with any button and only
/// forgets its press when its own release handler runs: the release goes
/// through untouched, and the click callback keeps the left button only.
#[derive(Clone, Default)]
pub(crate) struct Released(Rc<Cell<Option<MouseButton>>>);

impl Released {
    /// Handler to put, in capture, on what holds the text: it runs before
    /// the click callback of the same release.
    pub(crate) fn record(&self) -> impl Fn(&MouseUpEvent, &mut Window, &mut App) + 'static {
        let cell = Rc::clone(&self.0);
        move |event, _, _| cell.set(Some(event.button))
    }

    /// Was the release that clicks the left button?
    pub(crate) fn left(&self) -> bool {
        self.0.get() == Some(MouseButton::Left)
    }
}

/// What a click on a range needs.
struct Clicks {
    intents: Intents,
    released: Released,
}

/// Text of a message, block by block.
pub(crate) fn render(message: MessageId, text: &RichText, t: &Theme, intents: &Intents) -> Div {
    let place = |block: usize, item: usize| {
        ElementId::Name(SharedString::from(format!("{message}-{block}-{item}")))
    };
    let clicks = Clicks {
        intents: intents.clone(),
        released: Released::default(),
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .capture_any_mouse_up(clicks.released.record())
        .children(text.blocks.iter().enumerate().map(|(index, block)| {
            let id = |item: usize| place(index, item);
            match block {
                RichBlock::Paragraph(lines) => {
                    styled(id(0), lines, t.color.body, t, &clicks).into_any_element()
                }
                RichBlock::Code(code) => code_block(code, t).into_any_element(),
                RichBlock::Quote(lines) => div()
                    .border_l(t.size.border_thick)
                    .border_color(t.color.border_strong)
                    .pl(t.space.md)
                    .child(styled(id(0), lines, t.color.secondary, t, &clicks))
                    .into_any_element(),
                RichBlock::BulletList(lines) => list(
                    lines
                        .iter()
                        .enumerate()
                        .map(|(item, line)| (SharedString::from(BULLET), id(item), line)),
                    t,
                    &clicks,
                ),
                RichBlock::NumberedList(items) => list(
                    items.iter().enumerate().map(|(item, numbered)| {
                        let number = SharedString::from(format!("{}.", numbered.number));
                        (number, id(item), &numbered.line)
                    }),
                    t,
                    &clicks,
                ),
            }
        }))
}

/// List: the mark (bullet or number as written), then the line.
fn list<'a>(
    items: impl Iterator<Item = (SharedString, ElementId, &'a RichLine)>,
    t: &Theme,
    clicks: &Clicks,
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
                    clicks,
                )))
        }))
        .into_any_element()
}

/// Code block (F192): as is, monospace, distinct background, without
/// colors.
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

/// Lines of a block, joined by line breaks, in a single text;
/// clickable links and hidden spoilers.
fn styled(id: ElementId, lines: &[RichLine], ink: Hsla, t: &Theme, clicks: &Clicks) -> AnyElement {
    let (text, runs, targets) = pieces(lines, ink, t);
    let styled = StyledText::new(text).with_runs(runs);
    if targets.is_empty() {
        return styled.into_any_element();
    }
    let ranges = targets.iter().map(|(range, _)| range.clone()).collect();
    let (intents, released) = (clicks.intents.clone(), clicks.released.clone());
    InteractiveText::new(id, styled)
        .on_click(ranges, move |index, window, cx| {
            if !released.left() {
                return;
            }
            match targets.get(index) {
                Some((_, Target::Open(url))) => cx.open_url(url),
                Some((_, Target::Send(intent))) => intents.send(intent.clone()),
                Some((_, Target::Card(target))) => {
                    cx.stop_propagation();
                    intents.open_card(*target, window.mouse_position(), window);
                }
                None => {}
            }
        })
        .into_any_element()
}

/// Text of the lines, joined by line breaks, their runs, and the
/// clickable ranges: links, hidden spoilers and mentions of a member.
fn pieces(lines: &[RichLine], ink: Hsla, t: &Theme) -> (String, Vec<TextRun>, Targets) {
    let mut text = String::new();
    let mut runs = Vec::new();
    let mut targets: Targets = Vec::new();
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
                Look::Member { card, .. } => {
                    targets.push((start..text.len(), Target::Card(*card)));
                }
                Look::Text(_) | Look::Everyone(_) | Look::Code => {}
            }
        }
    }
    (text, runs, targets)
}

/// Font and colors of a piece.
fn style(run: &Run, ink: Hsla, t: &Theme) -> TextRun {
    let len = run.text.len();
    let mut out = match &run.look {
        Look::Text(emphasis)
        | Look::Member {
            style: emphasis,
            mentioned: false,
            ..
        } => text_run(len, *emphasis, ink, t),
        Look::Everyone(emphasis)
        | Look::Member {
            style: emphasis,
            mentioned: true,
            ..
        } => {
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
        // Cover and background of the same color: nothing can be read.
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

/// Text in the interface font, with its styles (F190).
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
