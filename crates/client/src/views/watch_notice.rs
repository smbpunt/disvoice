//! The agreement before the first video (F531): what YouTube learns, the pages
//! that say more, "Accept and watch" or "Cancel"; and its line in the settings,
//! where it is taken back. The links of the player are opened here, and only
//! here: they go to the pages written in the client ([`OutsidePage`]), never to
//! an address that came from somebody (F427).
//!
//! [`OutsidePage`]: disvoice_client_core::app::OutsidePage

use disvoice_client_core::app::{PageLinkView, WatchAgreementView, WatchSettingsView};
use gpui::{
    App, ClickEvent, Div, ParentElement as _, SharedString, Stateful, Styled as _, Window, div,
};

use super::controls::chip;
use super::modals::{self, card, paragraph};
use super::widgets::{ButtonKind, button, link, section_label};
use super::{Ctx, Pen};

/// The window of the agreement.
pub(crate) fn dialog(view: &WatchAgreementView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let click = |intent: &Option<_>| intent.clone().map(|intent| ctx.intents.on_click(intent));
    let sentences = view.sentences.iter();
    let links = view.links.iter().enumerate();
    let links = links.map(|(rank, page)| page_link(("watch-page", rank), page, ctx));
    card(&view.title, t)
        .children(sentences.map(|sentence| paragraph(sentence.clone(), t)))
        .child(
            div()
                .flex()
                .flex_col()
                .items_start()
                .gap(t.space.sm)
                .children(links),
        )
        .child(
            modals::buttons(t)
                .child(button(
                    "watch-decline",
                    view.decline.label.clone(),
                    ButtonKind::Secondary,
                    click(&view.decline.intent),
                    t,
                ))
                .child(button(
                    "watch-agree",
                    view.agree.label.clone(),
                    ButtonKind::Primary,
                    click(&view.agree.intent),
                    t,
                )),
        )
}

/// In the settings: is it given, the button that takes it back, our page.
pub(crate) fn settings(view: &WatchSettingsView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let withdraw = view.withdraw.as_ref().map(|withdraw| {
        let on_click = withdraw.intent.clone();
        let on_click = on_click.map(|intent| ctx.intents.on_click(intent));
        chip("watch-withdraw", withdraw.label.clone(), false, on_click, t)
    });
    div()
        .flex()
        .flex_col()
        .items_start()
        .gap(t.space.sm)
        .child(section_label(&view.title, t))
        .child(paragraph(view.state.clone(), t))
        .children(withdraw)
        .child(page_link("watch-privacy", &view.privacy, ctx))
}

/// Link to one of our fixed pages, in the system browser.
pub(crate) fn page_link<'a>(
    id: impl Into<gpui::ElementId>,
    view: &PageLinkView,
    ctx: impl Into<Pen<'a>>,
) -> Stateful<Div> {
    let page = view.page;
    let on_click = move |_: &ClickEvent, _: &mut Window, cx: &mut App| cx.open_url(page.address());
    link(
        id,
        SharedString::from(view.label.clone()),
        on_click,
        ctx.into().theme,
    )
}
