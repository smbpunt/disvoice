//! Categories and channels (F10, F11, F13): for whoever manages the channels,
//! their settings for the admins (F599, F611, `channel_settings`); each change
//! broadcasts to each session the layout it sees.

mod plan;
mod request;
mod store;

use std::sync::Arc;

use disvoice_protocol::{ClientMessage, ErrorCode, ImpactId, RoleKind, SettingValue, UserId};

pub(crate) use plan::LayoutEdit;
use plan::LayoutError;
pub(crate) use store::{Applied, CategoryWriter, ChannelDraft, ChannelWriter, DefaultsWriter};

use crate::agreement::{Consequences, opened_by, shortened_by};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Channels, Roles, Viewer, authorize, seen_layout};
use crate::storage::SqliteStore;
use crate::view::{Access, Change};
use store::{EditError, apply};

/// Handles a layout message received by `dispatch`.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    message: ClientMessage,
) -> Result<(), ErrorCode> {
    // `dispatch` routes only layout messages here.
    let (edit, confirmed) = LayoutEdit::from_message(message)
        .ok_or_else(|| internal("non-layout message routed to layout"))?;
    self::edit(context, caller, edit, confirmed).await
}

impl From<LayoutError> for ErrorCode {
    fn from(error: LayoutError) -> Self {
        match error {
            LayoutError::NotFound => ErrorCode::NotFound,
            LayoutError::HoldsHidden => ErrorCode::HoldsHiddenChannel,
            LayoutError::WouldOpen => ErrorCode::ChannelWouldOpen,
            LayoutError::WouldBeHidden => ErrorCode::ChannelWouldBeHidden,
            LayoutError::NotVoice | LayoutError::NothingAbove | LayoutError::NeverListed => {
                ErrorCode::InvalidState
            }
        }
    }
}

impl From<EditError> for ErrorCode {
    fn from(error: EditError) -> Self {
        match error {
            EditError::Refused(refused) => refused.into(),
            EditError::Unconfirmed(unconfirmed) => unconfirmed.into(),
            EditError::Store(error) => error.into(),
        }
    }
}

/// Applies a change requested by `caller`. The write publishes the new rights
/// (`storage::publication`): `layout_changed` to each session for which something
/// changed, then the participants of a voice channel deleted, or hidden from
/// them, leave it (`voice_left`). The rest follows here (`view::follow_layout`).
/// What needs an agreement other than `confirmed` changes nothing, and is
/// answered with what it would do (`agreement`).
pub(crate) async fn edit(
    context: &Context,
    caller: Caller,
    edit: LayoutEdit,
    confirmed: Option<ImpactId>,
) -> Result<(), ErrorCode> {
    let (by, action) = (caller.user_id, edit.action());
    let manages = move |powers| authorize(powers, action);
    let judge = move |store: &mut SqliteStore| match run(store, by, edit, confirmed) {
        Ok(change) => Ok(Ok(change)),
        Err(EditError::Unconfirmed(unconfirmed)) => Ok(Err(unconfirmed)),
        Err(error) => Err(error),
    };
    match context.run_if(by, manages, judge).await? {
        Ok(change) => crate::view::follow_layout(context, change, &[]).await,
        Err(unconfirmed) => Err(unconfirmed.refusal(context).await),
    }
}

/// Judges the change against what `by` sees and agreed to, and writes it
/// (F599, F609, F614).
fn run(
    store: &mut SqliteStore,
    by: UserId,
    edit: LayoutEdit,
    confirmed: Option<ImpactId>,
) -> Result<Change, EditError> {
    let before = Access::now(store)?;
    let viewer = store.viewer_now(by, None)?;
    if let LayoutEdit::SetSetting { value, .. } = &edit {
        check_list(&before.roles, value)?;
    }
    // What one does not see does not exist, whatever the edit.
    let layout = before.channels.layout();
    let edit = edit.on_whole(layout, &seen_layout(viewer, &before.channels))?;
    let chosen = edit.chooses_who_sees();
    let accepts = |applied: &Applied| {
        let channels = Channels::new(applied.after.clone(), &before.roles);
        let after = Access {
            roles: before.roles.clone(),
            channels: Arc::new(channels),
        };
        // Refused before anything is asked: no agreement of someone who is not
        // an admin opens a channel, and they are told no role (F599).
        stays_closed(viewer, &before.channels, &after.channels)?;
        let opened = if chosen {
            Vec::new()
        } else {
            opened_by(&before, &after)?
        };
        let consequences = Consequences::Channels {
            opened,
            shortened: shortened_by(&before, &after),
        };
        Ok(consequences.agreed(confirmed)?)
    };
    apply(store, edit, accepts)?;
    let after = Access::now(store)?;
    Ok(Change { before, after })
}

/// Does the list only have roles that a list may have? The admins do
/// everything, and what is open to the visitors is open to everyone (X194).
fn check_list(roles: &Roles, value: &SettingValue) -> Result<(), LayoutError> {
    let SettingValue::Allowed { roles: list, .. } = value else {
        return Ok(());
    };
    for id in list.as_slice() {
        match roles.role(*id).ok_or(LayoutError::NotFound)?.kind {
            RoleKind::Admin | RoleKind::Visitor => return Err(LayoutError::NeverListed),
            RoleKind::Everyone | RoleKind::Custom => {}
        }
    }
    Ok(())
}

/// What someone who is not an admin does shows no channel to more roles, held
/// or not, and nothing that they create is hidden from them (F599, X212).
fn stays_closed(viewer: Viewer, before: &Channels, after: &Channels) -> Result<(), LayoutError> {
    if viewer.powers.is_admin() {
        return Ok(());
    }
    if after.opened_since(before).next().is_some() {
        return Err(LayoutError::WouldOpen);
    }
    let known = before.layout();
    let seen = seen_layout(viewer, after);
    let hidden_channel = after.layout().channels.iter().any(|channel| {
        let created = known.channels.iter().all(|old| old.id != channel.id);
        created && seen.channels.iter().all(|shown| shown.id != channel.id)
    });
    let hidden_category = after.layout().categories.iter().any(|category| {
        let created = known.categories.iter().all(|old| old.id != category.id);
        created && seen.categories.iter().all(|shown| shown.id != category.id)
    });
    if hidden_channel || hidden_category {
        Err(LayoutError::WouldBeHidden)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
pub(crate) use tests::write;
