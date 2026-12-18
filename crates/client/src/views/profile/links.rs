//! Links part of the "Profile" tab (F294, F295): the links of the list with
//! their rebuilt address, the site to choose, the field for an address or
//! an account name, "Add", then "Save" of the list. The model judges what
//! is typed.

use disvoice_client_core::app::{Field, Intent, LinkView, LinksView, PartView, ProfileIntent};
use disvoice_client_core::i18n::ProfileLabel;
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::super::Ctx;
use super::super::controls::chip;
use super::super::modals::labeled;
use super::super::widgets::{ButtonKind, button, caption};
use super::{group, part_state};

/// The links part.
pub(super) fn render(view: &LinksView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let list = if view.links.is_empty() {
        div().child(caption(ProfileLabel::NoLinks.text(ctx.lang), t))
    } else {
        div().flex().flex_col().gap(t.space.sm).children(
            view.links
                .iter()
                .enumerate()
                .map(|(rank, link)| row(rank, link, ctx)),
        )
    };
    let saving = view.state == PartView::Saving;
    let save = Intent::Profile(ProfileIntent::SaveLinks);
    group(ProfileLabel::Links.text(ctx.lang), ctx)
        .child(list)
        .children(view.can_add.then(|| new_link(view, ctx, cx)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .child(button(
                    "profile-links-save",
                    ProfileLabel::Save.text(ctx.lang),
                    ButtonKind::Primary,
                    (!saving).then(|| ctx.intents.on_click(save)),
                    t,
                ))
                .children(part_state(&view.state, ctx)),
        )
}

/// A link of the list: site, account name, address, "Remove".
fn row(rank: usize, link: &LinkView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let remove = Intent::Profile(ProfileIntent::RemoveLink(rank));
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .gap(t.space.sm)
                        .child(
                            div()
                                .font_weight(t.weight.semibold)
                                .child(SharedString::from(link.site.clone())),
                        )
                        .child(SharedString::from(link.handle.clone())),
                )
                .child(caption(link.address.clone(), t)),
        )
        .child(chip(
            SharedString::from(format!("profile-link-remove-{rank}")),
            ProfileLabel::RemoveLink.text(ctx.lang),
            false,
            Some(ctx.intents.on_click(remove)),
            t,
        ))
}

/// The site to choose, the field and "Add".
fn new_link(view: &LinksView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let sites = div()
        .flex()
        .flex_wrap()
        .gap(t.space.xs)
        .children(view.sites.iter().map(|choice| {
            let intent = Intent::Profile(ProfileIntent::ChooseSite(choice.site));
            chip(
                SharedString::from(format!("profile-site-{:?}", choice.site)),
                choice.name.clone(),
                choice.chosen,
                Some(ctx.intents.on_click(intent)),
                t,
            )
        }));
    let add = Intent::Profile(ProfileIntent::AddLink);
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(sites)
        .child(labeled(
            ProfileLabel::LinkField.text(ctx.lang),
            ctx.input(Field::ProfileLink, cx),
            view.error.as_ref(),
            t,
        ))
        .child(div().flex().child(chip(
            "profile-link-add",
            ProfileLabel::AddLink.text(ctx.lang),
            false,
            Some(ctx.intents.on_click(add)),
            t,
        )))
}
