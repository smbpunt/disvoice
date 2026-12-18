//! Message the draft replies to (F211): the "Reply to
//! {nickname}" strip, put by "Reply", cancelled by its button or Escape,
//! removed when the targeted message is deleted (the draft stays) and on
//! channel change ([`Composer::park`]). During the editing of a
//! message, it is hidden and comes back with the draft.

use disvoice_protocol::{ChannelId, MessageBody, MessageId, UserId};

use super::Composer;
use crate::app::field_text::Revisions;

/// Message targeted by the reply being written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ReplyTarget {
    /// Targeted message.
    pub(crate) message: MessageId,
    /// Its author: the band reads their current nickname from the server
    /// state (F280).
    pub(crate) author_id: UserId,
    /// Nickname of its author on clicking "Reply": shown only when the
    /// state holds none.
    pub(crate) author: String,
}

/// Reply sent, kept with its request: on failure, its text
/// and its strip come back into the input of its channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SentReply {
    /// Text sent.
    pub(crate) body: MessageBody,
    /// Channel of the send.
    pub(crate) channel: ChannelId,
    /// Targeted message.
    pub(crate) target: ReplyTarget,
}

impl Composer {
    /// "Reply": the draft will reply to this message; nothing during the
    /// editing of a message, which cannot become a reply.
    pub(crate) fn start_reply(&mut self, target: ReplyTarget) {
        if self.editing.is_none() {
            self.reply = Some(target);
        }
    }

    /// Target of a failed send given back with its draft: kept for after
    /// the edit if one is under way; a strip already there stays.
    pub(crate) fn give_back_reply(&mut self, target: ReplyTarget) {
        if self.reply.is_none() {
            self.reply = Some(target);
        }
    }

    /// Strip displayed: that of the draft, except during an edit.
    pub(crate) fn replying(&self) -> Option<&ReplyTarget> {
        self.reply.as_ref().filter(|_| self.editing.is_none())
    }

    /// Strip button or Escape: the strip disappears, the draft
    /// stays; `false` if none was displayed.
    pub(crate) fn cancel_reply(&mut self) -> bool {
        if self.replying().is_none() {
            return false;
        }
        self.reply = None;
        true
    }

    /// Reply not sent: its text comes back like that of a failed
    /// send, and its strip with it if `target` is given.
    pub(crate) fn restore_reply(
        &mut self,
        body: &MessageBody,
        target: Option<ReplyTarget>,
        revisions: &mut Revisions,
    ) {
        if self.editing.is_none() && self.draft.text().is_empty() {
            self.rewrite(body.as_str(), revisions);
            if target.is_some() {
                self.reply = target;
            }
        }
    }

    /// A message is deleted: the strip that targets it disappears, the
    /// draft stays and will go out as an ordinary message.
    pub(crate) fn reply_target_deleted(&mut self, id: MessageId) {
        if self
            .reply
            .as_ref()
            .is_some_and(|target| target.message == id)
        {
            self.reply = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Outgoing;
    use super::*;
    use crate::app::field_text::Revisions;

    fn target(id: u64) -> ReplyTarget {
        ReplyTarget {
            message: MessageId::new(id).unwrap(),
            author_id: UserId::new(2).unwrap(),
            author: "bob".into(),
        }
    }

    fn typed(text: &str) -> Composer {
        let mut composer = Composer::default();
        composer.edited(text.into());
        composer
    }

    /// F211: the strip placed, the draft goes out as a reply, then it
    /// disappears; cancelled, it goes out as an ordinary message.
    #[test]
    fn the_band_makes_the_next_message_a_reply() {
        let mut revisions = Revisions::default();
        let mut composer = typed("salut");
        composer.start_reply(target(7));
        assert_eq!(composer.replying(), Some(&target(7)));
        assert!(matches!(
            composer.take(&mut revisions),
            Some(Outgoing::Reply(body, sent)) if body.as_str() == "salut" && sent == target(7)
        ));
        assert_eq!(composer.replying(), None);
        composer.edited("encore".into());
        composer.start_reply(target(7));
        assert!(composer.cancel_reply());
        assert!(!composer.cancel_reply());
        assert!(matches!(
            composer.take(&mut revisions),
            Some(Outgoing::New(_))
        ));
    }

    /// F211: the targeted message deleted, the strip goes and the draft
    /// stays; another deleted message does not touch it.
    #[test]
    fn a_deleted_target_removes_the_band_but_keeps_the_draft() {
        let mut composer = typed("brouillon");
        composer.start_reply(target(7));
        composer.reply_target_deleted(MessageId::new(8).unwrap());
        assert!(composer.replying().is_some());
        composer.reply_target_deleted(MessageId::new(7).unwrap());
        assert_eq!(composer.replying(), None);
        assert_eq!(composer.draft().text(), "brouillon");
    }

    /// F211, F33: during an edit, the strip is hidden and
    /// "Reply" does nothing; it comes back with the draft, and the
    /// edit sent stays an edit.
    #[test]
    fn editing_hides_the_band_until_it_ends() {
        let mut revisions = Revisions::default();
        let mut composer = typed("ma réponse");
        composer.start_reply(target(7));
        let edited = MessageId::new(3).unwrap();
        composer.start_edit(edited, "ancien", &mut revisions);
        assert_eq!(composer.replying(), None);
        composer.start_reply(target(9));
        assert!(!composer.cancel_reply(), "Escape cancels the edit");
        assert!(matches!(
            composer.take(&mut revisions),
            Some(Outgoing::Edit(id, _)) if id == edited
        ));
        assert_eq!(composer.replying(), Some(&target(7)));
        assert_eq!(composer.draft().text(), "ma réponse");
    }

    /// F211: the strip is specific to the channel, it disappears when
    /// the channel is changed.
    #[test]
    fn changing_channel_drops_the_band() {
        let mut revisions = Revisions::default();
        let mut composer = typed("texte");
        composer.start_reply(target(7));
        assert_eq!(composer.park(&mut revisions), "texte");
        composer.unpark("texte", &mut revisions);
        assert_eq!(composer.replying(), None);
    }
}
