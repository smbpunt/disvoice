//! "Profile" tab of the settings (F304): the connected server whose profile
//! is set, my picture, nickname, tagline and links on it (only the parts
//! it enables, F305), my refusal of direct messages and my blocked
//! members (F335, F339), my status (F284), the automatic absence (F288,
//! F292), then the identity (F63). Every rule is the model's: this file
//! only draws the view and sends the clicks.

mod direct;
mod identity;
mod links;
mod photo;

use disvoice_client_core::app::{
    AutoAwayView, Field, Intent, MyPartsView, MyProfileView, PartView, ProfileIntent, ProfileView,
    ReadingView, SettingsTab,
};
use disvoice_client_core::i18n::ProfileLabel;
use gpui::{App, Div, ParentElement as _, SharedString, Styled as _, div};

use super::Ctx;
use super::controls::{chip, toggle};
use super::modals::{labeled, paragraph};
use super::settings::section;
use super::widgets::{ButtonKind, Face, button, caption, error_text, section_label};
pub(crate) use identity::token;
pub(crate) use photo::{pick_photo, preview_source};

/// Content of the tab.
pub(crate) fn render(view: &ProfileView, ctx: &Ctx, cx: &App) -> Div {
    section(SettingsTab::Profile.text(ctx.lang), ctx)
        .child(servers(view, ctx))
        .children(view.mine.as_ref().map(|mine| mine_parts(mine, ctx, cx)))
        .children(
            view.mine
                .as_ref()
                .and_then(|mine| mine.direct.as_ref())
                .map(|part| direct::render(part, ctx)),
        )
        .child(statuses(view, ctx))
        .child(auto_away(&view.auto_away, ctx))
        .child(identity::render(&view.identity, ctx, cx))
}

/// The connected servers, the chosen one solid (F304); none: what the
/// page still sets.
fn servers(view: &ProfileView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let group = group(ProfileLabel::Server.text(ctx.lang), ctx);
    if view.servers.is_empty() {
        return group.child(paragraph(ProfileLabel::NoServer.text(ctx.lang), t));
    }
    group.child(
        div()
            .flex()
            .flex_wrap()
            .gap(t.space.sm)
            .children(view.servers.iter().map(|choice| {
                let intent = Intent::Profile(ProfileIntent::ChooseServer(choice.server));
                chip(
                    SharedString::from(format!("profile-server-{}", choice.server)),
                    choice.name.clone(),
                    choice.chosen,
                    Some(ctx.intents.on_click(intent)),
                    t,
                )
            })),
    )
}

/// Picture, nickname, tagline and links on the chosen server, once my
/// profile is read; before, what stands and "Retry".
fn mine_parts(mine: &MyProfileView, ctx: &Ctx, cx: &App) -> Div {
    let t = ctx.theme;
    let column = div().flex().flex_col().gap(t.space.xl);
    let parts = match &mine.reading {
        ReadingView::Loading => {
            return column.child(caption(ProfileLabel::Loading.text(ctx.lang), t));
        }
        ReadingView::Failed(why) => {
            let retry = Intent::Profile(ProfileIntent::RetryProfile);
            return column.children(error_text(Some(why), t)).child(button(
                "profile-retry",
                ProfileLabel::Retry.text(ctx.lang),
                ButtonKind::Secondary,
                Some(ctx.intents.on_click(retry)),
                t,
            ));
        }
        ReadingView::Read(parts) => parts,
    };
    column
        .children(
            parts.photo.as_ref().map(|view| {
                photo::render(view, Face::new(&mine.monogram, mine.photo.as_ref()), ctx)
            }),
        )
        .child(nickname(parts, ctx, cx))
        .children(parts.tagline.as_ref().map(|tagline| {
            let save = Intent::Profile(ProfileIntent::SaveTagline);
            text_part(
                Field::ProfileTagline,
                ProfileLabel::Tagline,
                (save, &tagline.state),
                ctx,
                cx,
            )
            .child(caption(ProfileLabel::TaglineHint.text(ctx.lang), t))
        }))
        .children(
            parts
                .links
                .as_ref()
                .map(|view| links::render(view, ctx, cx)),
        )
}

fn nickname(mine: &MyPartsView, ctx: &Ctx, cx: &App) -> Div {
    let save = Intent::Profile(ProfileIntent::SaveNickname);
    let state = (save, &mine.nickname_state);
    text_part(
        Field::ProfileNickname,
        ProfileLabel::Nickname,
        state,
        ctx,
        cx,
    )
}

/// A one-field part: its field, "Save" and how its saving stands.
fn text_part(
    field: Field,
    title: ProfileLabel,
    (save, state): (Intent, &PartView),
    ctx: &Ctx,
    cx: &App,
) -> Div {
    let t = ctx.theme;
    let id = SharedString::from(format!("profile-save-{field:?}"));
    let saving = *state == PartView::Saving;
    div()
        .flex()
        .flex_col()
        .gap(t.space.sm)
        .child(labeled(title.text(ctx.lang), ctx.input(field, cx), None, t))
        .child(
            div()
                .flex()
                .items_center()
                .gap(t.space.md)
                .child(button(
                    id,
                    ProfileLabel::Save.text(ctx.lang),
                    ButtonKind::Primary,
                    (!saving).then(|| ctx.intents.on_click(save)),
                    t,
                ))
                .children(part_state(state, ctx)),
        )
}

/// How a saved part stands, if there is something to say.
pub(super) fn part_state(state: &PartView, ctx: &Ctx) -> Option<Div> {
    let t = ctx.theme;
    match state {
        PartView::Idle => None,
        PartView::Saving => Some(caption(ProfileLabel::Saving.text(ctx.lang), t)),
        PartView::Saved => {
            Some(caption(ProfileLabel::Saved.text(ctx.lang), t).text_color(t.color.online_text))
        }
        PartView::Failed(why) => error_text(Some(why), t).map(Div::whitespace_normal),
    }
}

/// My status, for all my servers (F284).
fn statuses(view: &ProfileView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    group(ProfileLabel::Status.text(ctx.lang), ctx).child(
        div()
            .flex()
            .flex_wrap()
            .gap(t.space.sm)
            .children(view.statuses.iter().map(|choice| {
                let intent = Intent::Profile(ProfileIntent::ChooseStatus(choice.status));
                chip(
                    SharedString::from(format!("profile-status-{:?}", choice.status)),
                    choice.label.clone(),
                    choice.chosen,
                    Some(ctx.intents.on_click(intent)),
                    t,
                )
            })),
    )
}

/// "Go away automatically" and its delay; greyed out without an idle
/// source (F288, F292).
fn auto_away(view: &AutoAwayView, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    let label = ProfileLabel::AutoAway.text(ctx.lang);
    let setting = if view.available {
        let intent = Intent::Profile(ProfileIntent::ToggleAutoAway);
        div().child(toggle("profile-auto-away", label, view.on, intent, ctx))
    } else {
        div()
            .flex()
            .flex_col()
            .gap(t.space.xs)
            .child(
                div()
                    .text_color(t.color.muted)
                    .child(SharedString::from(label)),
            )
            .child(caption(ProfileLabel::Unavailable.text(ctx.lang), t))
    };
    let delays = div()
        .flex()
        .flex_wrap()
        .items_center()
        .gap(t.space.sm)
        .child(caption(ProfileLabel::AwayDelay.text(ctx.lang), t));
    let delays = delays.children(view.delays.iter().map(|choice| {
        let intent = Intent::Profile(ProfileIntent::SetAwayDelay(choice.delay));
        chip(
            SharedString::from(format!("profile-away-{:?}", choice.delay)),
            choice.label.clone(),
            choice.chosen && view.available,
            view.available.then(|| ctx.intents.on_click(intent)),
            t,
        )
    }));
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(setting)
        .child(delays)
}

/// A group of the tab under its title.
pub(super) fn group(title: &str, ctx: &Ctx) -> Div {
    let t = ctx.theme;
    div()
        .flex()
        .flex_col()
        .gap(t.space.md)
        .child(section_label(title, t))
}
