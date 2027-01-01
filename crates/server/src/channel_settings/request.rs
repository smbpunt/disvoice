//! Requests on the settings of the channels, for the admins (F604, F611).

use disvoice_protocol::{ErrorCode, ServerMessage, SettingsEvent, SettingsRequest, SettingsScope};

use super::explain;
use super::view::{UnknownScope, settings_of};
use crate::layout::{self, LayoutEdit};
use crate::net::dispatch::Caller;
use crate::net::{Context, internal};
use crate::rights::{Action, authorize};
use crate::server_info::LayoutStore;
use crate::storage::SqliteStore;

impl From<UnknownScope> for ErrorCode {
    fn from(error: UnknownScope) -> Self {
        match error {
            UnknownScope::NotFound => Self::NotFound,
            UnknownScope::OutOfBounds(error) => internal(error),
        }
    }
}

/// Handles a request on the settings of the channels: read, or changed like the
/// rest of the layout.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request: SettingsRequest,
) -> Result<(), ErrorCode> {
    let (edit, confirmed) = match request {
        SettingsRequest::FetchSettings { scope } => return fetch(context, caller, scope).await,
        SettingsRequest::ExplainAccess {
            channel_id,
            subject,
        } => return explain::answer(context, caller, channel_id, subject).await,
        SettingsRequest::SetSetting {
            scope,
            value,
            confirmed,
        } => (LayoutEdit::SetSetting { scope, value }, confirmed),
        SettingsRequest::ResetSetting {
            scope,
            key,
            confirmed,
        } => (LayoutEdit::ResetSetting { scope, key }, confirmed),
        SettingsRequest::ResetSettings { scope, confirmed } => {
            (LayoutEdit::ResetSettings { scope }, confirmed)
        }
    };
    layout::edit(context, caller, edit, confirmed).await
}

/// `fetch_settings`: judged by what the caller may do now; the answer goes to
/// their session alone.
async fn fetch(context: &Context, caller: Caller, scope: SettingsScope) -> Result<(), ErrorCode> {
    let judge = |powers| authorize(powers, Action::SetChannels);
    let read = move |store: &mut SqliteStore| {
        let channels = store.channels_now()?;
        settings_of(channels.layout(), scope).map_err(ErrorCode::from)
    };
    let settings = context.run_if(caller.user_id, judge, read).await?;
    let event = SettingsEvent::Settings {
        scope,
        settings: Box::new(settings),
    };
    let message = ServerMessage::Settings(event);
    let answered = context.hub.answer(caller.session(), message).await;
    answered.map_err(internal)
}
