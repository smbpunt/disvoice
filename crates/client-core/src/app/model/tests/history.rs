//! History requests found among the effects of the model.

use super::*;

/// Upward history page request, if there is one among the
/// effects, with its `before` (`None`: `latest`).
pub(super) fn history_request(commands: &[Command]) -> Option<(ChannelId, Option<MessageId>)> {
    use disvoice_protocol::HistoryAnchor;
    history_anchor(commands).map(|(channel, anchor)| match anchor {
        HistoryAnchor::Latest => (channel, None),
        HistoryAnchor::Before { message_id } => (channel, Some(message_id)),
        other => panic!("unexpected anchor: {other:?}"),
    })
}

/// History page requested among the effects, with its anchor.
pub(super) fn history_anchor(
    commands: &[Command],
) -> Option<(ChannelId, disvoice_protocol::HistoryAnchor)> {
    commands.iter().find_map(|command| match command {
        Command::FetchHistory {
            channel, anchor, ..
        } => Some((*channel, *anchor)),
        _ => None,
    })
}
