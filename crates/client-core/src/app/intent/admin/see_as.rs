//! « Voir comme » (F610), for the admins: what a role or a member may do in a
//! channel, and why. It only reads.

use disvoice_protocol::{AccessSubject, ChannelId};

/// Action of the « Voir comme » page. The eye of a row sends the same choice as
/// the page does once open.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminSeeAsIntent {
    /// Shows this channel: for the same role or member, otherwise for everybody.
    Channel(ChannelId),
    /// Shows this role or this member: in the same channel, otherwise in the
    /// first one.
    Subject(AccessSubject),
    /// Back to the list of the tab.
    Close,
}
