//! Chat du canal affiché : messages avec auteur, date et heure (F31),
//! marque « modifié » et droits (F33, F34), historique (F32), zone
//! d'écriture (F30).

use disvoice_protocol::{ChatMessage, MAX_MESSAGE_CHARS, Role};

use super::super::model::{AppModel, Slot};
use super::channels::kind;
use super::{ChatView, ComposerView, HistoryView, MessageView, field_view};
use crate::state::ServerState;

/// Chat du canal affiché sur ce serveur.
pub(super) fn view(model: &AppModel, slot: &Slot, state: &ServerState) -> Option<ChatView> {
    let channel_id = slot.channel?;
    let channel = state
        .channels()
        .iter()
        .find(|channel| channel.id == channel_id)?;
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
        history,
        messages: state
            .messages(channel_id)
            .into_iter()
            .map(|message| message_view(model, state, message))
            .collect(),
        composer: composer_view(model, slot, channel.name.as_str()),
    })
}

fn message_view(model: &AppModel, state: &ServerState, message: &ChatMessage) -> MessageView {
    let own = message.author_id == state.user_id();
    MessageView {
        id: message.id,
        author: message.author_nickname.to_string(),
        time: model.zone.format(message.created_at),
        body: message.body.to_string(),
        edited: message.edited_at.is_some(),
        own,
        can_edit: own,
        can_delete: own || state.role() == Role::Admin,
        editing: model.composer.editing() == Some(message.id),
    }
}

fn composer_view(model: &AppModel, slot: &Slot, channel: &str) -> ComposerView {
    let composer = &model.composer;
    let chars = composer.chars();
    let editing = composer.editing().is_some();
    ComposerView {
        draft: field_view(composer.draft()),
        placeholder: if editing {
            "Modifier le message (Échap pour annuler)".to_owned()
        } else {
            format!("Écrire dans #{channel}")
        },
        counter: format!("{chars} / {MAX_MESSAGE_CHARS}"),
        over_limit: chars > MAX_MESSAGE_CHARS,
        editing,
        error: composer.error().map(str::to_owned),
        enabled: slot.is_online(),
    }
}
