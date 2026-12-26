//! Chat of the shown channel: messages with author, date and time (F31),
//! "edited" mark and permitted actions (F33, F34, F226), mentions with
//! the current nickname (F281), highlighted mentions and messages that mention or answer me (F112, F115, F215),
//! quoted message line (F212, F213), history (F32), composer (F30) and
//! proposed nicknames (F113); formatted text, or raw in a channel without
//! formatting (F190 to F202); message targeted by a jump, back to the
//! latest messages and requested scrolling (F214).

use std::sync::Arc;

use disvoice_protocol::{ChannelFormatting, ChannelId, HistoryAnchor, MAX_MESSAGE_CHARS};

use super::super::composer::FormatButton;
use super::super::intent::Intent;
use super::super::model::playback::Together;
use super::super::model::{AppModel, Place, Slot, candidates};
use super::channels::kind;
use super::message::message_view;
use super::{
    ChatCall, ChatKindView, ChatView, ComposerView, FieldView, HistoryView, MessageView,
    SuggestionView, ToolbarButtonView, field_view, lookup, marks, mentions, reactions, replies,
};
use crate::i18n::{ChatText, DirectText, FormattingLabel, Lang, PlaybackText};
use crate::servers::ServerId;
use crate::state::{PlaceInfo, ServerState, WindowPlace};

/// Chat of the channel displayed on this server; `voice` is the active voice,
/// all servers combined (F07).
pub(super) fn view(
    model: &AppModel,
    slot: &Slot,
    state: &ServerState,
    voice: Option<(ServerId, ChannelId)>,
) -> Option<ChatView> {
    let channel_id = slot.channel?;
    let info = state.place(channel_id)?;
    let (title, kind, placeholder) = heading(info, state, model.lang());
    let place = (slot.id, channel_id, info.formatting());
    let online = slot.is_online();
    let (history, newer) = edges(slot, state, channel_id);
    let together = Together::of((slot.id, channel_id), state, voice, online);
    let loaded = state.messages(channel_id);
    let marks = marks::marks(model, state, (slot.id, channel_id), &loaded);
    Some(ChatView {
        id: channel_id,
        title,
        kind,
        call: ChatCall::of((slot.id, channel_id), voice),
        history,
        newer,
        messages: messages(model, || {
            loaded
                .iter()
                .map(|message| {
                    message_view(model, state, message, (place, online, together), &marks)
                })
                .collect()
        }),
        back_to_latest: !model.thread.sees_latest(state.window_place(channel_id)),
        scroll: model.thread.order(),
        pins_open: model.side.shown.pins().is_some(),
        composer: composer_view(model, slot, placeholder, state, place, voice),
        closed: super::direct::entry_closed(slot, state, channel_id, model.lang()),
        picker: reactions::picker(model, state, (slot.id, channel_id)),
        viewer: super::image_viewer::viewer(model, state, (slot.id, channel_id)),
        notices: marks.lead.clone(),
        typing: marks.typing.clone(),
        group: group_actions(info, state, (model.lang(), online)),
    })
}

/// Messages of the thread: those of the last screen while nothing may have
/// changed them, otherwise drawn. In tests, always drawn and compared: a
/// wake-up that wrongly keeps them fails there.
fn messages(model: &AppModel, draw: impl Fn() -> Arc<[MessageView]>) -> Arc<[MessageView]> {
    let Some(kept) = model.drawn_messages() else {
        return draw();
    };
    #[cfg(test)]
    assert_eq!(*kept, draw(), "a wake-up kept messages that changed");
    Arc::clone(kept)
}

/// What the header of a displayed group offers (F379).
fn group_actions(
    info: PlaceInfo<'_>,
    state: &ServerState,
    (lang, online): (Lang, bool),
) -> Option<super::GroupActionsView> {
    match info {
        PlaceInfo::Conversation(conversation) => {
            super::groups::actions(lang, state, conversation, online)
        }
        PlaceInfo::Channel(_) => None,
    }
}

/// Title, kind and placeholder of the composer of a place: a channel by
/// its name, a conversation by the other participant (F323).
fn heading(info: PlaceInfo<'_>, state: &ServerState, lang: Lang) -> (String, ChatKindView, String) {
    match info {
        PlaceInfo::Channel(channel) => {
            let name = channel.name.to_string();
            let placeholder = ChatText::WritePlaceholder(name.clone()).text(lang);
            (
                name,
                ChatKindView::Channel(kind(&channel.kind)),
                placeholder,
            )
        }
        PlaceInfo::Conversation(conversation) => {
            let name = super::direct::name(state, conversation);
            let placeholder = DirectText::WritePlaceholder(name.clone()).text(lang);
            (name, ChatKindView::Direct, placeholder)
        }
    }
}

/// Top and bottom of the loaded messages (F32, F214): the awaited page
/// loads on the side of its anchor, `after` at the bottom, the others at the top.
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

fn composer_view(
    model: &AppModel,
    slot: &Slot,
    placeholder: String,
    state: &ServerState,
    (_, channel_id, formatting): Place,
    voice: Option<(ServerId, ChannelId)>,
) -> ComposerView {
    let composer = &model.composer;
    let chars = composer.chars();
    let editing = composer.editing().is_some();
    // Nicknames searched only while a mention is being typed.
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
            placeholder
        },
        counter: format!("{chars} / {MAX_MESSAGE_CHARS}"),
        over_limit: chars > MAX_MESSAGE_CHARS,
        editing,
        reply: replies::band(model, state),
        error: composer.error_in(model.lang()),
        enabled: slot.is_online(),
        suggestions: commands(model, state, (slot.id, channel_id), voice)
            .or_else(|| reactions::suggestions(model, formatting))
            .unwrap_or_else(|| mentions::suggestions(composer.proposed(&candidates))),
        lookup: lookup::view(model, (slot.id, channel_id)),
        toolbar: toolbar(model, slot, formatting),
        emoji: reactions::emoji_button(model, slot),
        files: super::transfers::composer_files(
            model,
            slot.is_online(),
            state,
            (slot.id, channel_id),
        ),
    }
}

/// The commands offered after `!` (F529), each explained; nothing else once a
/// command is written (F514). `None`: the other lists have their turn.
fn commands(
    model: &AppModel,
    state: &ServerState,
    place: (ServerId, ChannelId),
    voice: Option<(ServerId, ChannelId)>,
) -> Option<Vec<SuggestionView>> {
    let offered = model.offered_commands(place, state, voice);
    let Some(list) = model.composer.commands_proposed(&offered) else {
        return model.writes_command(place).then(Vec::new);
    };
    let rows = list.words.iter().enumerate();
    let rows = rows.map(|(index, word)| SuggestionView {
        label: word.written().to_owned(),
        help: Some(PlaybackText::Help(*word, state.features().music).text(model.lang())),
        selected: index == list.selected,
        intent: Intent::PickSuggestion(index),
    });
    Some(rows.collect())
}

/// Toolbar of the composer (F195): absent in a channel
/// without formatting (F200) and offline, where typing is too.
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
