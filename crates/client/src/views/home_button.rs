//! The house of the top row in a server, back to the home (F165, F589): just
//! left of the search bar, or of its place for an offline server. It is set
//! apart from the bar, which stays exactly centred on the window.

use disvoice_client_core::app::Intent;
use disvoice_client_core::i18n::{Lang, ServersLabel};
use gpui::{
    Div, InteractiveElement as _, IntoElement as _, ParentElement as _, Stateful,
    StatefulInteractiveElement as _, Styled as _, div, svg,
};

use super::controls::by_tab;
use crate::icons;
use crate::intents::Intents;
use crate::theme::Theme;
use crate::tooltip::Tooltip;

#[cfg(test)]
mod tests;

/// The house, with « Accueil » under the pointer. It blocks the mouse, so it
/// does not move the window, and takes the keyboard by Tab.
pub(crate) fn button(intents: &Intents, lang: Lang, t: &Theme) -> Stateful<Div> {
    let hover = t.color.hover;
    let button = div()
        .id("home")
        .debug_selector(|| "home".into())
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(t.size.home_button)
        .rounded(t.radius.lg)
        .border(t.size.border)
        .border_color(t.color.border_strong)
        .bg(t.color.field)
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .occlude()
        .child(
            svg()
                .path(icons::HOUSE)
                .size(t.size.icon)
                .text_color(t.color.text),
        )
        .tooltip(Tooltip::text(ServersLabel::Home.text(lang)))
        .on_click(intents.on_click(Intent::OpenHome));
    by_tab(button, t)
}

/// Layer over the whole top row: the place of the search bar, centred, filled
/// or not, and the house hung on its left. The layer itself takes no mouse
/// event.
pub(crate) fn beside_search(home: Stateful<Div>, search: Option<Div>, t: &Theme) -> Div {
    let place = div()
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .w(t.search.bar_width)
        .min_w(t.search.bar_min_width)
        .h(t.size.home_button)
        .children(search)
        .child(
            div()
                .absolute()
                .top_0()
                .right_full()
                .mr(t.space.xl)
                .child(home.into_any_element()),
        );
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(place)
}
