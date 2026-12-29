//! One message: the author's avatar (F300), author, date and time (F31),
//! both opening the author's card on a left click (F308), formatted text
//! with its
//! links, spoilers and highlighted mentions (F190 to F202, F112), which is
//! selected with the mouse (F560), lit when
//! it mentions me (F115) or is targeted by a jump (F214), "modifié" and pin
//! marks (F219), quoted message line (F212, F213), its images and files
//! (F240 to F243), the note of a playback (F539), the preview of its first link (F384 to F386), and its
//! actions: hover bar, menu on a right click or
//! on "…" (F226).
//! Drawn by the virtualised thread list, outside the context of the other
//! views: it only gets what it draws.

use disvoice_client_core::app::MessageView;
use disvoice_client_core::i18n::{ChatText, Lang};
use gpui::prelude::FluentBuilder as _;
use gpui::{
    Div, Entity, InteractiveElement as _, IntoElement, MouseButton, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div,
};

use super::TitleZones;
use super::attachments::{self, NearPictures, PictureCache};
use super::link_preview;
use super::message_actions::{self, MenuAnchor};
use super::note;
use super::pins;
use super::reactions;
use super::replies;
use super::rich_text;
use super::thread_text::ThreadText;
use super::widgets::{AvatarSize, Face, avatar};
use crate::intents::Intents;
use crate::theme::Theme;

/// What the drawing of a message reads.
pub(crate) struct Painter<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) lang: Lang,
    pub(crate) intents: &'a Intents,
    /// Where the open menu of a message is drawn (F226).
    pub(crate) menu: &'a MenuAnchor,
    /// Selected text of the thread (F560).
    pub(crate) text: &'a ThreadText,
    /// Zones of the title bar, which an open menu lets through (F556).
    pub(crate) title_zones: &'a TitleZones,
    /// Picture cache of the window (F240 to F242).
    pub(crate) pictures: &'a Entity<PictureCache>,
    /// Pictures drawn by the thread (F240).
    pub(crate) near: &'a NearPictures,
}

/// Row of a message.
pub(crate) fn render(message: &MessageView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let group = SharedString::from(format!("message-{}", message.id));
    // Font, size and color set here: the thread list lays out each
    // message separately, without inheriting from the root.
    lit(message, ctx)
        .group(group.clone())
        .relative()
        .w_full()
        .font_family(t.font.ui)
        .text_size(t.text.md)
        .text_color(t.color.text)
        .flex()
        .flex_col()
        .px(t.space.md)
        .py(t.space.xs)
        .rounded(t.radius.md)
        .on_mouse_down(
            MouseButton::Right,
            ctx.menu.on_right_click(message.id, ctx.intents),
        )
        .children(
            message
                .quote
                .as_ref()
                .map(|quote| replies::quote(message.id, quote, ctx)),
        )
        .child(
            div()
                .flex()
                .gap(t.space.lg)
                .child(face(message, ctx))
                .child(body(message, ctx)),
        )
        .child(message_actions::bar(message, ctx, group))
        .children(
            message
                .menu
                .as_deref()
                .map(|menu| message_actions::menu(message.id, menu, ctx)),
        )
}

/// Heading, text, images and files, reactions, beside the avatar.
fn body(message: &MessageView, ctx: &Painter<'_>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .child(heading(message, ctx))
        .child(content(message, ctx))
        // Images and files under the text, also in a channel without
        // formatting (F240, F246).
        .children(attachments::render(&message.attachments, ctx))
        // The preview of its first link (F384 to F386).
        .children(
            message
                .link_preview
                .as_ref()
                .and_then(|preview| link_preview::render(message.id, preview, ctx)),
        )
        .children(reactions::chips(message.id, &message.reactions, ctx))
}

/// Its formatted text, or the note of a playback (F539).
fn content(message: &MessageView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    match &message.note {
        Some(note) => note::render(message.id, note, ctx),
        None => div()
            .text_color(t.color.body)
            .whitespace_normal()
            .child(rich_text::render(message.id, &message.text, ctx.text, t)),
    }
}

/// Avatar of the author: their picture, or their initials (F300); a left
/// click opens their card (F308), a right click stays the message's menu.
fn face(message: &MessageView, ctx: &Painter<'_>) -> impl IntoElement {
    let t = ctx.theme;
    let face = Face::new(&message.author_monogram, message.author_photo.as_ref());
    let size = AvatarSize::new(t.size.avatar_md, t.text.sm);
    avatar(face, size, ctx.pictures, t)
        .id(SharedString::from(format!("author-face-{}", message.id)))
        .mt(t.space.hair)
        .cursor_pointer()
        .on_click(ctx.intents.on_open_card(message.author_card))
}

/// Background of the row: under the pointer, mentioning me (F115),
/// targeted by a jump (F214), being edited, its menu open (F226).
fn lit(message: &MessageView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    let hover = t.color.hover;
    div()
        .hover(move |style| style.bg(hover))
        .when(message.mentions_me, |row| {
            row.bg(t.color.mentioned)
                .border_l(t.size.border_thick)
                .border_color(t.color.accent)
        })
        // Message targeted by a jump (F214): theme color, without
        // animation or timer.
        .when(message.focused, |row| {
            row.bg(t.color.target)
                .border_l(t.size.border_thick)
                .border_color(t.color.mention_ink)
        })
        .when(message.editing, |row| row.bg(t.color.selected))
        // Menu open: the message stays lit as under the pointer (F226).
        .when(message.menu_open(), |row| row.bg(hover))
}

fn heading(message: &MessageView, ctx: &Painter<'_>) -> Div {
    let t = ctx.theme;
    let author = if message.own {
        t.color.accent_text
    } else {
        t.color.text
    };
    let small = |text: SharedString| {
        div()
            .text_size(t.text.xs)
            .text_color(t.color.muted)
            .child(text)
    };
    div()
        .flex()
        .items_center()
        .gap(t.space.md)
        .child(
            div()
                .id(SharedString::from(format!("author-name-{}", message.id)))
                .font_weight(t.weight.semibold)
                .text_color(author)
                .cursor_pointer()
                .hover(|style| style.underline())
                .on_click(ctx.intents.on_open_card(message.author_card))
                .child(SharedString::from(message.author.clone())),
        )
        .child(small(SharedString::from(message.time.clone())))
        .when(message.edited, |row| {
            row.child(small(ChatText::Edited.text(ctx.lang).into()))
        })
        .when(message.pin.pinned, |row| row.child(pins::marker(ctx)))
}
