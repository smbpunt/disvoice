//! Rows of the "Canaux" tab moved by their handle (F581): what each place of
//! the list is for a channel and for a category. The gestures are those of
//! every list ([`super::moves`]); where a row goes is decided by `client-core`
//! ([`AdminChannelsView::moves`]).

#[cfg(test)]
mod tests;

use disvoice_client_core::app::{
    AdminChannelIntent, AdminChannelsView, AdminIntent, AdminTab, AdminTarget, AppView, CategoryId,
    Intent, ModalView, PlaceSpot,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{App, Div, Pixels, SharedString, Stateful};

use super::moves::{self, Dragged, Handle, Moves, Part, Zones};
use super::{Ctx, Pen};

/// Category and rank of a row on screen: only to see that it moved.
pub(super) type Rank = (Option<CategoryId>, usize);

/// Moves of the list, kept between two draws.
pub(crate) type ListMoves = Moves<AdminTarget, Rank>;

impl ListMoves {
    /// Before each draw of the window: away from the tab, the list goes back to
    /// its top.
    pub(crate) fn follow(&self, view: &AppView) {
        let shown =
            matches!(&view.modal, Some(ModalView::Admin(admin)) if admin.tab == AdminTab::Channels);
        if !shown {
            self.left();
        }
    }
}

fn act(action: AdminChannelIntent) -> Intent {
    Intent::Admin(AdminIntent::Channels(action))
}

/// Handle of a row: dragged, it takes the row away; ↑ and ↓ move it by one
/// place.
pub(super) fn handle(target: AdminTarget, name: &str, rank: Rank, ctx: &Ctx) -> Stateful<Div> {
    let row = Dragged {
        entry: target,
        name: SharedString::from(name.to_owned()),
    };
    let handle = Handle {
        row,
        rank,
        hint: AdminLabel::MoveHint.text(ctx.lang),
        lift: act(AdminChannelIntent::Lift),
        push: move |arrow| act(AdminChannelIntent::Push(target, arrow)),
    };
    moves::handle(ctx.list_moves, handle, Pen::from(ctx))
}

/// The places where the row being dragged may be let go. Nothing outside a
/// drag.
pub(super) struct Drops<'a>(Zones<'a, AdminTarget, PlaceSpot>);

impl<'a> Drops<'a> {
    pub(super) fn new(view: &'a AdminChannelsView, ctx: &'a Ctx<'a>, cx: &App) -> Self {
        Self(Zones {
            held: ctx.list_moves.held(cx),
            moves: Box::new(|held, spot| view.moves(held, spot)),
            drop: |held, spot| act(AdminChannelIntent::Drop(held, spot)),
            pen: Pen::from(ctx),
        })
    }

    /// A channel goes over or under another, or at the end of what is over a
    /// category and at its start. `above`: room between the row and the one
    /// over it.
    pub(super) fn on_row(&self, row: Div, target: AdminTarget, above: Pixels) -> Div {
        match self.0.held {
            Some(AdminTarget::Channel(_)) => self.around(row, target, above),
            Some(AdminTarget::Category(_)) | None => row,
        }
    }

    /// A category goes over or under another one and its channels; `None`:
    /// those outside any, which stay first.
    pub(super) fn on_group(&self, group: Div, target: Option<AdminTarget>, above: Pixels) -> Div {
        match (self.0.held, target) {
            (Some(AdminTarget::Category(_)), Some(target)) => self.around(group, target, above),
            (Some(AdminTarget::Category(_)), None) => {
                self.0
                    .zone(group, Part::WholeTo(Pixels::ZERO), PlaceSpot::First)
            }
            (Some(AdminTarget::Channel(_)) | None, _) => group,
        }
    }

    /// Over the list, a row goes to its top. `below`: room down to the list.
    pub(super) fn over_the_list(&self, element: Div, below: Pixels) -> Div {
        self.0.zone(element, Part::WholeTo(below), PlaceSpot::First)
    }

    /// Under the list, it goes to its end. `above`: room up to the list.
    pub(super) fn under_the_list(&self, element: Div, above: Pixels) -> Div {
        self.0
            .zone(element, Part::WholeFrom(above), PlaceSpot::Last)
    }

    fn around(&self, element: Div, target: AdminTarget, above: Pixels) -> Div {
        let sides = [PlaceSpot::Before(target), PlaceSpot::After(target)];
        self.0.halves(element, above, sides)
    }
}
