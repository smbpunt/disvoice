//! Chat du canal affiché : messages avec auteur, date et heure (F31),
//! marque « modifié » et droits (F33, F34), mentions mises en évidence et
//! message qui me mentionne surligné (F112, F115), historique (F32), zone
//! d'écriture (F30) et pseudos proposés (F113).

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ChatMessage, MAX_MESSAGE_CHARS, Role, UserId};

use super::super::model::{AppModel, Slot, candidates, mentions_me};
use super::channels::kind;
use super::{
    ChatCall, ChatView, ComposerView, FieldView, HistoryView, MessageView, field_view, mentions,
};
use crate::i18n::ChatText;
use crate::servers::ServerId;
use crate::state::ServerState;

/// Chat du canal affiché sur ce serveur ; `voice` est le vocal actif,
/// tous serveurs confondus (F07).
pub(super) fn view(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    voice: Option<(ServerId, ChannelId)>,
) -> Option<ChatView> {
    let channel_id = slot.channel?;
    let channel = state
        .channels()
        .iter()
        .find(|channel| channel.id == channel_id)?;
    let known = mentions::known_nicknames(state, channel_id);
    let history = if slot.loading.contains(&channel_id) {
        HistoryView::Loading
    } else if state.history_complete(channel_id) {
        HistoryView::Complete
    } else {
        HistoryView::More
    };
    Some(ChatView {
        id: channel_id,
        title: channel.name.to_string(),
        kind: kind(&channel.kind),
        call: ChatCall::of((slot.id, channel_id), voice),
        history,
        messages: state
            .messages(channel_id)
            .into_iter()
            .map(|message| message_view(model, state, message, &known))
            .collect(),
        composer: composer_view(model, slot, channel.name.as_str(), state, channel_id),
    })
}

fn message_view(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    known: &HashMap<UserId, &str>,
) -> MessageView {
    let own = message.author_id == state.user_id();
    MessageView {
        id: message.id,
        author: message.author_nickname.to_string(),
        time: model.zone.format_in(message.created_at, model.lang()),
        body: message.body.to_string(),
        segments: mentions::message_segments(message, known),
        mentions_me: mentions_me(state, message),
        edited: message.edited_at.is_some(),
        own,
        can_edit: own,
        can_delete: own || state.role() == Role::Admin,
        editing: model.composer.editing() == Some(message.id),
    }
}

fn composer_view(
    model: &AppModel,
    slot: &Slot,
    channel: &str,
    state: &ServerState,
    channel_id: ChannelId,
) -> ComposerView {
    let composer = &model.composer;
    let chars = composer.chars();
    let editing = composer.editing().is_some();
    // Pseudos cherchés seulement pendant la frappe d'une mention.
    let candidates = if composer.mentioning() {
        candidates(state, channel_id)
    } else {
        Vec::new()
    };
    ComposerView {
        draft: FieldView {
            cursor: Some(composer.caret()),
            ..field_view(composer.draft())
        },
        placeholder: if editing {
            ChatText::EditPlaceholder.text(model.lang())
        } else {
            ChatText::WritePlaceholder(channel.to_owned()).text(model.lang())
        },
        counter: format!("{chars} / {MAX_MESSAGE_CHARS}"),
        over_limit: chars > MAX_MESSAGE_CHARS,
        editing,
        error: composer.error_in(model.lang()),
        enabled: slot.is_online(),
        suggestions: mentions::suggestions(composer.proposed(&candidates)),
    }
}
