//! Actions on replies (F211, F216). A click on the quoted message is
//! an ordinary jump (`Intent::JumpToMessage`, F214); Escape cancels the
//! strip like its button (`Intent::Cancel`).

use disvoice_protocol::MessageId;

/// User action on replies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReplyIntent {
    /// "Reply" on a message of the displayed channel: the "Reply
    /// to {nickname}" strip is displayed above the input (F211).
    Start(MessageId),
    /// Cancel button of the strip (F211).
    Cancel,
    /// "Notify me when my messages are replied to" box of the
    /// "Appearance" tab (F216).
    ToggleNotice,
}
