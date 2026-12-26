//! Chat of the shown channel: messages with author, date and time (F31),
//! "edited" mark and permitted actions (F33, F34, F226), mentions with
//! the current nickname (F281), highlighted mentions and messages that mention or answer me (F112, F115, F215),
//! quoted message line (F212, F213), history (F32), composer (F30) and
//! proposed nicknames (F113); formatted text, or raw in a channel without
//! formatting (F190 to F202); message targeted by a jump, back to the
//! latest messages and requested scrolling (F214).

use std::sync::Arc;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, ChatMessage, HistoryAnchor, MAX_MESSAGE_CHARS,
};

use super::super::composer::FormatButton;
use super::super::intent::{CardTarget, Intent};
use super::super::model::replies::notifies_me;
use super::super::model::{AppModel, Place, Slot, candidates};
use super::super::monogram::Monogram;
use super::actions::{self, Standing};
use super::channels::kind;
use super::rich::{Marks, RichText, rich_text};
use super::{
    ChatCall, ChatKindView, ChatView, ComposerView, FieldView, HistoryView, MessageView,
    SuggestionView, ToolbarButtonView, field_view, marks, mentions, reactions, replies,
};
use crate::i18n::{ChatText, DirectText, FormattingLabel, Lang, PlaybackText};
use crate::servers::ServerId;
use crate::state::shown::{Shown, written};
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
                .map(|message| message_view(model, state, message, (place, online), &marks))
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

fn message_view(
    model: &AppModel,
    state: &ServerState,
    message: &ChatMessage,
    (place, online): (Place, bool),
    marks: &marks::Marks,
) -> MessageView {
    let (body, spans) = written(&message.content);
    let shown = state.shown(body, spans);
    let own = message.author_id == state.user_id();
    let standing = Standing {
        online,
        own,
        authority: state.authority(place.1),
        entry: state.entry(place.1),
        pin: message.pin,
    };
    let menu_open = model
        .message_menu
        .is_open_on((place.0, place.1), message.id);
    let (bar, menu) = actions::views(message, &shown.text, standing, model.lang(), menu_open);
    let author = message.author_nickname.to_string();
    MessageView {
        id: message.id,
        author_monogram: Monogram::of(&author),
        author_photo: model.photo_key(
            state,
            (place.0, message.author_id),
            message.author_avatar.as_ref(),
        ),
        author_card: CardTarget::new(place.0, message.author_id),
        author,
        time: model.zone.format_in(message.created_at, model.lang()),
        text: text(model, message, &shown, place),
        body: shown.text.into_owned(),
        mentions_me: notifies_me(state, message, model.notifications.prefs.replies),
        quote: replies::quote(model, state, message),
        edited: message.edited_at.is_some(),
        own,
        bar,
        menu,
        editing: model.composer.editing() == Some(message.id),
        focused: model.thread.focused() == Some(message.id),
        reactions: reactions::message(model, state, (place.0, place.1), message.id),
        pin: super::pins::message_pin(model, state, place, message),
        attachments: super::attachments::attachments(model, (place.0, place.1), message),
        link_preview: super::link_preview::preview(model, state, message, place),
        seen: marks.seen_under(message.id),
        notices: marks.lines_under(message.id),
    }
}

/// Text of a message ready to draw, from its document kept by the
/// model and its displayed text `shown`, computed once for the message
/// (F281). The screen parses nothing: the engine updates the documents
/// before each screen (`AppModel::sync_bodies`). A message it has not
/// seen stays empty, and the engine tests see it.
fn text(model: &AppModel, message: &ChatMessage, shown: &Shown<'_>, place: Place) -> RichText {
    let Some(kept) = model.bodies.shown(place, message) else {
        return RichText::default();
    };
    let marks = Marks {
        server: place.0,
        message: message.id,
        mentions: &message.mentions,
        shown,
        revealed: kept.revealed,
        raw_code: kept.raw_code,
    };
    rich_text(kept.document, &marks)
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
        help: Some(PlaybackText::Help(*word).text(model.lang())),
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
