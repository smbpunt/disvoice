//! Replies on screen (F211 to F213, F216): quoted message line above
//! a reply, "Reply to {nickname}" band above the input, checkbox
//! of the "Appearance" tab. Everything is prepared here; the interface draws.

use disvoice_protocol::{ChatMessage, Reply};

use super::super::intent::{Intent, ReplyIntent};
use super::super::interface_prefs::ReplyNotice;
use super::super::model::AppModel;
use super::excerpt::{ExcerptPart, or_file, parts};
use crate::i18n::{CommonLabel, ReplyLabel, ReplyText};
use crate::state::ServerState;

/// Quoted message line, above a reply (F212, F213).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuoteView {
    /// Readable quoted message: a click jumps to it (F214).
    Available {
        /// Pseudo courant de son auteur.
        author: String,
        /// Start of its text, on one line, spoilers hidden (F193).
        excerpt: Vec<ExcerptPart>,
        /// Click action: jump to the quoted message.
        jump: Intent,
    },
    /// Quoted message deleted, or unreadable to me: "Message deleted"
    /// (catalogue text), without a click.
    Unavailable,
}

/// Band above the input while writing a reply (F211).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyBandView {
    /// "Reply to {nickname}".
    pub label: String,
    /// "Cancel": cancel button, which sends
    /// `Intent::Reply(ReplyIntent::Cancel)` (Esc too).
    pub cancel_label: String,
}

/// "Notify me when someone replies to my messages" checkbox (F216).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyNoticeView {
    /// Checkbox label.
    pub label: String,
    /// Ticked.
    pub on: bool,
    /// Click action.
    pub intent: Intent,
}

/// Line of the message quoted by this message, if it is a reply. The excerpt
/// comes from those the model keeps (`AppModel::sync_bodies`): a
/// quoted message it has not seen has an empty excerpt.
pub(super) fn quote(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
) -> Option<QuoteView> {
    Some(match message.reply.as_ref()? {
        Reply::Available {
            message_id,
            author_nickname,
            content,
            ..
        } => QuoteView::Available {
            author: author_nickname.to_string(),
            excerpt: or_file(
                model
                    .bodies
                    .quotes
                    .get(*message_id)
                    .map(|excerpt| {
                        let shown = state.shown(content.body_text(), content.mention_spans());
                        parts(excerpt, &shown)
                    })
                    .unwrap_or_default(),
                content.body_text(),
                content.attachment(),
            ),
            jump: Intent::JumpToMessage(message.channel_id, *message_id),
        },
        Reply::Unavailable => QuoteView::Unavailable,
    })
}

/// Band of the composer, if the draft replies to a message.
/// Its author's nickname is the one the server state holds now (F280),
/// the one kept on "Reply" otherwise.
pub(super) fn band(model: &AppModel, state: &ServerState) -> Option<ReplyBandView> {
    let target = model.composer.replying()?;
    let lang = model.lang();
    let author = state
        .nickname_of(target.author_id)
        .map_or_else(|| target.author.clone(), ToString::to_string);
    Some(ReplyBandView {
        label: ReplyText::ReplyingTo(author).text(lang),
        cancel_label: CommonLabel::Cancel.text(lang).to_owned(),
    })
}

/// Checkbox of the "Appearance" tab.
pub(super) fn notice(model: &AppModel) -> ReplyNoticeView {
    ReplyNoticeView {
        label: ReplyLabel::Notice.text(model.lang()).to_owned(),
        on: model.interface.reply_notice == ReplyNotice::On,
        intent: Intent::Reply(ReplyIntent::ToggleNotice),
    }
}
