//! Chat of the shown channel: messages with author, date and time (F31),
//! "modifié" mark and permitted actions (F33, F34, F226), highlighted
//! mentions and messages that mention or answer me (F112, F115, F215),
//! quoted message line (F212, F213), history (F32), composer (F30) and
//! proposed nicknames (F113); formatted text, or raw in a channel without
//! formatting (F190 to F202); message targeted by a jump, back to the
//! latest messages and requested scrolling (F214).

use std::collections::HashMap;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ChatMessage, HistoryAnchor, MAX_MESSAGE_CHARS, UserId,
};

use super::super::composer::FormatButton;
use super::super::model::replies::notifies_me;
use super::super::model::{AppModel, Place, Slot, candidates};
use super::actions::{self, Standing};
use super::channels::kind;
use super::rich::{Marks, RichText, rich_text};
use super::{
    ChatCall, ChatView, ComposerView, FieldView, HistoryView, MessageView, ToolbarButtonView,
    field_view, mentions, reactions, replies,
};
use crate::i18n::{ChatText, FormattingLabel};
use crate::servers::ServerId;
use crate::state::{ServerState, WindowPlace};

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
    let place = (slot.id, channel_id, channel.formatting);
    let online = slot.is_online();
    let (history, newer) = edges(slot, state, channel_id);
    Some(ChatView {
        id: channel_id,
        title: channel.name.to_string(),
        kind: kind(&channel.kind),
        call: ChatCall::of((slot.id, channel_id), voice),
        history,
        newer,
        messages: state
            .messages(channel_id)
            .into_iter()
            .map(|message| message_view(model, state, message, &known, place, online))
            .collect(),
        back_to_latest: !model.thread.sees_latest(state.window_place(channel_id)),
        scroll: model.thread.order(),
        pins_open: model.side.shown.pins().is_some(),
        composer: composer_view(model, slot, channel.name.as_str(), state, place),
        picker: reactions::picker(model, state, (slot.id, channel_id)),
        search: super::search::bar(model),
    })
}

/// Haut et bas des messages chargés (F32, F214) : la page attendue se
/// charge du côté de son ancre, `after` en bas, les autres en haut.
fn edges(slot: &Slot, state: &ServerState, channel: ChannelId) -> (HistoryView, HistoryView) {
    let loading = slot.loading.contains(&channel);
    let below = matches!(
        state.awaited_history(channel),
        Some(HistoryAnchor::After { .. })
    );
    let history = if loading && !below {
        HistoryView::Loading
    } else if state.history_complete(channel) {
        HistoryView::Complete
    } else {
        HistoryView::More
    };
    let newer = match state.window_place(channel) {
        WindowPlace::Latest => HistoryView::Complete,
        WindowPlace::Detached if loading && below => HistoryView::Loading,
        WindowPlace::Detached => HistoryView::More,
    };
    (history, newer)
}

fn message_view(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    known: &HashMap<UserId, &str>,
    place: Place,
    online: bool,
) -> MessageView {
    let own = message.author_id == state.user_id();
    let standing = Standing {
        online,
        own,
        role: state.role(),
        pin: message.pin,
    };
    MessageView {
        id: message.id,
        author: message.author_nickname.to_string(),
        time: model.zone.format_in(message.created_at, model.lang()),
        body: message.body.to_string(),
        text: text(model, message, known, place),
        mentions_me: notifies_me(state, message, model.interface.reply_notice),
        quote: replies::quote(model, message),
        edited: message.edited_at.is_some(),
        own,
        actions: actions::views(message, standing, model.lang()),
        menu_open: model
            .message_menu
            .is_open_on((place.0, place.1), message.id),
        editing: model.composer.editing() == Some(message.id),
        focused: model.thread.focused() == Some(message.id),
        reactions: reactions::message(model, state, (place.0, place.1), message.id),
        pin: super::pins::message_pin(model, state, place, message),
    }
}

/// Texte d'un message prêt à dessiner, depuis son document gardé par le
/// modèle. L'écran n'analyse rien : le moteur met les documents à jour
/// avant chaque écran (`AppModel::sync_bodies`). Un message qu'il n'a pas
/// vu reste vide, et les tests du moteur le voient.
fn text(
    model: &AppModel,
    message: &ChatMessage,
    known: &HashMap<UserId, &str>,
    place: Place,
) -> RichText {
    let Some(kept) = model.bodies.shown(place, message.id, message.body.as_str()) else {
        return RichText::default();
    };
    let names = mentions::mentioned_names(message, known);
    let marks = Marks {
        message: message.id,
        names: &names,
        revealed: kept.revealed,
        raw_code: kept.raw_code,
    };
    rich_text(kept.document, &marks)
}

fn composer_view(
    model: &AppModel,
    slot: &Slot,
    channel: &str,
    state: &ServerState,
    (_, channel_id, formatting): Place,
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
            anchor: composer.anchor(),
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
        reply: replies::band(model),
        error: composer.error_in(model.lang()),
        enabled: slot.is_online(),
        suggestions: reactions::suggestions(model, formatting)
            .unwrap_or_else(|| mentions::suggestions(composer.proposed(&candidates))),
        toolbar: toolbar(model, slot, formatting),
        emoji: reactions::emoji_button(model, slot),
    }
}

/// Barre d'outils de la zone d'écriture (F195) : absente dans un canal
/// sans mise en forme (F200) et hors ligne, où la saisie l'est aussi.
fn toolbar(model: &AppModel, slot: &Slot, formatting: ChannelFormatting) -> Vec<ToolbarButtonView> {
    match formatting {
        ChannelFormatting::Enabled if slot.is_online() => FormatButton::ALL
            .into_iter()
            .map(|button| ToolbarButtonView {
                button,
                label: FormattingLabel::Button(button)
                    .text(model.lang())
                    .to_owned(),
            })
            .collect(),
        ChannelFormatting::Enabled | ChannelFormatting::Disabled => Vec::new(),
    }
}
