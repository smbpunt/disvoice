//! Information banner (F559): one line, whatever it says, its whole text under
//! the pointer. Its kind gives its colors and its icon; the time it stays is
//! the model's, which is told when the pointer is on it.

use disvoice_client_core::app::{Intent, NoticeView};
use disvoice_client_core::i18n::{CommonLabel, NoticeKind};
use gpui::{
    Div, Hsla, InteractiveElement as _, ParentElement as _, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::Ctx;
use super::widgets::{LinkGround, link_on, panel};
use crate::notice_icons;
use crate::theme::Theme;
use crate::tooltip::{TipSide, Tooltip};

/// Colors of a kind.
pub(super) struct Look {
    pub(super) ground: Hsla,
    pub(super) ink: Hsla,
    pub(super) border: Hsla,
    /// Ground of "Close".
    link: LinkGround,
}

pub(super) fn look(kind: NoticeKind, t: &Theme) -> Look {
    let c = &t.color;
    match kind {
        NoticeKind::Success => Look {
            ground: c.panel,
            ink: c.online_text,
            border: c.online,
            link: LinkGround::Panel,
        },
        NoticeKind::Information => Look {
            ground: c.panel,
            ink: c.text,
            border: c.border,
            link: LinkGround::Panel,
        },
        NoticeKind::Failure | NoticeKind::Important => Look {
            ground: c.alert,
            ink: c.on_alert,
            border: c.alert,
            link: LinkGround::Alert,
        },
    }
}

/// The banner; `side`: where its whole text opens. It keeps the same name wherever it is laid: GPUI then goes on
/// knowing whether the pointer is on it.
pub(crate) fn bar(view: &NoticeView, side: TipSide, ctx: &Ctx) -> Stateful<Div> {
    let t = ctx.theme;
    let look = look(view.kind, t);
    let intents = ctx.intents.clone();
    panel(t)
        .id("notice")
        .flex()
        .flex_none()
        .items_center()
        .gap(t.space.md)
        .px(t.space.x2l)
        .py(t.space.md)
        .rounded(t.radius.xl)
        .border_color(look.border)
        .bg(look.ground)
        .text_size(t.text.md)
        .text_color(look.ink)
        .child(
            svg()
                .path(notice_icons::of(view.kind))
                .size(t.size.icon)
                .flex_none()
                .text_color(look.ink),
        )
        .child(
            div()
                // Named by its text: another one under the pointer opens its own
                // tooltip.
                .id(SharedString::from(view.text.clone()))
                .flex_1()
                .min_w_0()
                .truncate()
                .tooltip(Tooltip::on(side, view.text.clone()))
                .child(SharedString::from(view.text.clone())),
        )
        .child(
            link_on(
                "dismiss-notice",
                CommonLabel::Close.text(ctx.lang),
                ctx.intents.on_click(view.dismiss.clone()),
                look.link,
                t,
            )
            .flex_none(),
        )
        .on_hover(move |hovered, _, _| intents.send(Intent::HoverNotice(*hovered)))
}
