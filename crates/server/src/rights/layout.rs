//! The layout as each user sees it (F74, F110): the channels hidden from
//! them and the categories that hold only such channels are left out.

use disvoice_protocol::{ChannelId, ChannelInfo};

use super::{Viewer, can_see_voice};
use crate::server_info::Layout;

/// Layout as a user sees it: without the channels hidden from
/// them, nor the categories that contain only such channels
/// (F74). An empty category stays visible; the channel where they are invited
/// stays visible (F110).
pub(crate) fn visible_layout(viewer: Viewer, layout: &Layout) -> Layout {
    let channels: Vec<ChannelInfo> = layout
        .channels
        .iter()
        .filter(|channel| can_see_voice(viewer, channel.id, channel.audience))
        .cloned()
        .collect();
    let categories = layout
        .categories
        .iter()
        .filter(|category| {
            let in_category = |channel: &&ChannelInfo| channel.category_id == Some(category.id);
            let all_hidden = layout.channels.iter().any(|channel| in_category(&channel))
                && !channels.iter().any(|channel| in_category(&channel));
            !all_hidden
        })
        .cloned()
        .collect();
    Layout {
        categories,
        channels,
    }
}

/// Channels a user sees in a layout.
pub(crate) fn visible_channels(viewer: Viewer, layout: &Layout) -> Vec<ChannelId> {
    visible_layout(viewer, layout)
        .channels
        .iter()
        .map(|channel| channel.id)
        .collect()
}
