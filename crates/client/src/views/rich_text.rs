//! Text of a formatted message (F190 to F202), as the model
//! prepared it: each block becomes a selectable text ([`ThreadPart`], F560),
//! one font and style per piece, whose clickable ranges are
//! the links, the hidden spoilers and the mentions of a member (F308).
//! Nothing is decided here: a link opens the very text of its piece, a
//! hidden spoiler sends the action the model gave it, a mention opens
//! the card the model gave it. Only the left button clicks: a right
//! click stays the message's menu (F226), a middle click does nothing.

use std::cell::Cell;
use std::ops::Range;

use disvoice_client_core::app::{
    CardTarget, Emphasis, Intent, Look, MessageId, RichBlock, RichLine, RichText, Run, part_starts,
};
use gpui::{
    AnyElement, App, Div, FontStyle, Hsla, IntoElement as _, ParentElement as _, Pixels, Point,
    SharedString, StrikethroughStyle, Styled as _, TextRun, UnderlineStyle, Window, div, font,
};

use super::thread_text::{ThreadPart, ThreadText};
use crate::intents::Intents;
use crate::theme::Theme;

/// Bullet of a list.
const BULLET: &str = "\u{2022}";

/// Clickable ranges of a text and what each does; only a hidden spoiler
/// sends an action.
type Targets = Vec<(Range<usize>, Target)>;

/// Effect of a click on a range.
#[derive(Clone)]
pub(crate) enum Target {
    /// Opens this address, the displayed text of the link (F202).
    Open(SharedString),
    /// Model action (spoiler revealed).
    Send(Intent),
    /// Card of the mentioned member, opened near the click (F308).
    Card(CardTarget),
}

/// Does what a click at `at` on a range does.
pub(crate) fn act(
    target: &Target,
    at: Point<Pixels>,
    intents: &Intents,
    window: &Window,
    cx: &mut App,
) {
    match target {
        Target::Open(url) => cx.open_url(url),
        Target::Send(intent) => intents.send(intent.clone()),
        Target::Card(target) => {
            cx.stop_propagation();
            intents.open_card(*target, at, window);
        }
    }
}

/// The texts of a message, each with its place in the text that is selected
/// and copied (F560).
struct Parts<'a> {
    message: MessageId,
    starts: Vec<usize>,
    /// Rank of the next one, in the order of the screen.
    next: Cell<usize>,
    thread: &'a ThreadText,
}

impl Parts<'_> {
    /// Place of the text drawn now.
    fn place(&self) -> (MessageId, usize) {
        let rank = self.next.replace(self.next.get() + 1);
        let start = self.starts.get(rank).copied().unwrap_or_default();
        (self.message, start)
    }
}

/// Text of a message, block by block.
pub(crate) fn render(message: MessageId, text: &RichText, thread: &ThreadText, t: &Theme) -> Div {
    let parts = Parts {
        message,
        starts: part_starts(text),
        next: Cell::new(0),
        thread,
    };
    div()
        .flex()
        .flex_col()
        .gap(t.space.xs)
        .children(text.blocks.iter().map(|block| {
            match block {
                RichBlock::Paragraph(lines) => {
                    styled(lines, t.color.body, t, &parts).into_any_element()
                }
                RichBlock::Code(code) => code_block(code, t, &parts).into_any_element(),
                RichBlock::Quote(lines) => div()
                    .border_l(t.size.border_thick)
                    .border_color(t.color.border_strong)
                    .pl(t.space.md)
                    .child(styled(lines, t.color.secondary, t, &parts))
                    .into_any_element(),
                RichBlock::BulletList(lines) => list(
                    lines.iter().map(|line| (SharedString::from(BULLET), line)),
                    t,
                    &parts,
                ),
                RichBlock::NumberedList(items) => list(
                    items.iter().map(|numbered| {
                        let number = SharedString::from(format!("{}.", numbered.number));
                        (number, &numbered.line)
                    }),
                    t,
                    &parts,
                ),
            }
        }))
}

/// List: the mark (bullet or number as written), then the line.
fn list<'a>(
    items: impl Iterator<Item = (SharedString, &'a RichLine)>,
    t: &Theme,
    parts: &Parts<'_>,
) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .children(items.map(|(mark, line)| {
            div()
                .flex()
                .gap(t.space.md)
                .pl(t.space.xs)
                .child(div().flex_none().text_color(t.color.muted).child(mark))
                .child(div().flex_1().min_w_0().child(styled(
                    std::slice::from_ref(line),
                    t.color.body,
                    t,
                    parts,
                )))
        }))
        .into_any_element()
}

/// Code block (F192): as is, monospace, distinct background, without
/// colors.
fn code_block(code: &str, t: &Theme, parts: &Parts<'_>) -> Div {
    let run = code_run(code.len(), t);
    let text = ThreadPart::new(
        parts.place(),
        code.to_owned(),
        vec![run],
        &[],
        parts.thread,
        t,
    );
    div()
        .bg(t.color.code)
        .rounded(t.radius.sm)
        .px(t.space.md)
        .py(t.space.sm)
        .child(text)
}

/// Lines of a block, joined by line breaks, in a single text;
/// clickable links and hidden spoilers.
fn styled(lines: &[RichLine], ink: Hsla, t: &Theme, parts: &Parts<'_>) -> ThreadPart {
    let (text, runs, targets) = pieces(lines, ink, t);
    let hidden: Vec<Range<usize>> = targets
        .iter()
        .filter(|(_, target)| matches!(target, Target::Send(_)))
        .map(|(range, _)| range.clone())
        .collect();
    ThreadPart::new(parts.place(), text, runs, &hidden, parts.thread, t).targets(targets)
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
            let mut out = code_run(len, t);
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

/// Code, inline or in a block (F192).
fn code_run(len: usize, t: &Theme) -> TextRun {
    let mut run = text_run(len, Emphasis::default(), t.color.body, t);
    run.font.family = t.font.code.into();
    run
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
