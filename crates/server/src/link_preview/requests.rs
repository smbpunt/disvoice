//! Requests of protocol 10: removal of a preview (F394, F395, by the chat)
//! and settings (F398, F399, `admin`).

use disvoice_protocol::{ErrorCode, LinkPreviewRequest};

use super::admin;
use crate::net::Context;
use crate::net::dispatch::Caller;

/// Handles a request of protocol 10. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) async fn handle(
    context: &Context,
    caller: Caller,
    request: LinkPreviewRequest,
) -> Result<(), ErrorCode> {
    match request {
        LinkPreviewRequest::RemoveLinkPreview { message_id } => {
            crate::chat::previews::remove_preview(context, caller, message_id).await
        }
        LinkPreviewRequest::GetLinkPreviewSettings => admin::get(context, caller).await,
        LinkPreviewRequest::SetLinkPreviewSettings(settings) => {
            admin::set(context, caller, settings).await
        }
    }
}
