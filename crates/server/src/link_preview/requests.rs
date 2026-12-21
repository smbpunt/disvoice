//! Requests of protocol 10: removal of a preview and settings (F394 to
//! F399). Not served yet: every request answers `invalid_state`, whatever
//! the role, so that no answer says anything about a message.

use disvoice_protocol::{ErrorCode, LinkPreviewRequest};

/// Handles a request of protocol 10. Exhaustive and without wildcard: a new
/// request forces a decision here.
pub(crate) fn handle(request: &LinkPreviewRequest) -> Result<(), ErrorCode> {
    match request {
        LinkPreviewRequest::RemoveLinkPreview { .. }
        | LinkPreviewRequest::GetLinkPreviewSettings
        | LinkPreviewRequest::SetLinkPreviewSettings(_) => Err(ErrorCode::InvalidState),
    }
}

#[cfg(test)]
mod tests {
    use disvoice_protocol::{FeatureState, LinkPreviewSettings, MessageId, PreviewDomains};

    use super::*;

    #[test]
    fn every_request_is_refused_for_now() {
        let settings = LinkPreviewSettings {
            state: FeatureState::Enabled,
            allowed_domains: PreviewDomains::default(),
            blocked_domains: PreviewDomains::default(),
        };
        for request in [
            LinkPreviewRequest::RemoveLinkPreview {
                message_id: MessageId::new(1).unwrap(),
            },
            LinkPreviewRequest::GetLinkPreviewSettings,
            LinkPreviewRequest::SetLinkPreviewSettings(settings),
        ] {
            assert_eq!(handle(&request), Err(ErrorCode::InvalidState));
        }
    }
}
