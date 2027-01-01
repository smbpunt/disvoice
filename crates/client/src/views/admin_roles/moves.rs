//! Roles moved by their handle (F595): only those the admins created do, and
//! they stay between Admin and the visitors. The gestures are those of every
//! list ([`moves`](super::super::moves)); where a role goes is decided by
//! `client-core` ([`AdminRolesView::moves`]).

use disvoice_client_core::app::{
    AdminRoleIntent, AdminRolesView, AdminTab, AppView, ModalView, RoleId, RoleSpot,
};
use disvoice_client_core::i18n::AdminLabel;
use gpui::{App, Div, Pixels, SharedString, Stateful};

use super::super::moves::{self, Dragged, Handle, Moves, Part, Zones};
use super::super::{Ctx, Pen};
use super::act;

/// Moves of the list, kept between two draws; a role stands at its rank.
pub(crate) type RoleMoves = Moves<RoleId, usize>;

impl RoleMoves {
    /// Before each draw of the window: away from the tab, the list goes back to
    /// its top.
    pub(crate) fn follow_roles(&self, view: &AppView) {
        let shown =
            matches!(&view.modal, Some(ModalView::Admin(admin)) if admin.tab == AdminTab::Roles);
        if !shown {
            self.left();
        }
    }
}

/// Handle of a role: dragged, it takes the role away; ↑ and ↓ move it by one
/// place.
pub(super) fn handle(id: RoleId, name: &str, rank: usize, ctx: &Ctx) -> Stateful<Div> {
    let row = Dragged {
        entry: id,
        name: SharedString::from(name.to_owned()),
    };
    let handle = Handle {
        row,
        rank,
        hint: AdminLabel::MoveHint.text(ctx.lang),
        lift: act(AdminRoleIntent::Lift),
        push: move |arrow| act(AdminRoleIntent::Push(id, arrow)),
    };
    moves::handle(ctx.role_moves, handle, Pen::from(ctx))
}

/// The places where the role being dragged may be let go. Nothing outside a
/// drag.
pub(super) struct Drops<'a>(Zones<'a, RoleId, RoleSpot>);

impl<'a> Drops<'a> {
    pub(super) fn new(view: &'a AdminRolesView, ctx: &'a Ctx<'a>, cx: &App) -> Self {
        Self(Zones {
            held: ctx.role_moves.held(cx),
            moves: Box::new(|held, spot| view.moves(held, spot)),
            drop: |held, spot| act(AdminRoleIntent::Drop(held, spot)),
            pen: Pen::from(ctx),
        })
    }

    pub(super) fn on_row(&self, row: Div, id: RoleId) -> Div {
        let sides = [RoleSpot::Before(id), RoleSpot::After(id)];
        self.0.halves(row, Pixels::ZERO, sides)
    }

    /// Over the roles that move, Admin included, a role goes to the top.
    pub(super) fn over_the_list(&self, element: Div) -> Div {
        self.0
            .zone(element, Part::WholeTo(Pixels::ZERO), RoleSpot::First)
    }

    /// Under them, from the visitors down, it goes to the end.
    pub(super) fn under_the_list(&self, element: Div) -> Div {
        self.0
            .zone(element, Part::WholeFrom(Pixels::ZERO), RoleSpot::Last)
    }
}
