//! Emojis and reactions on screen (F203 to F210): pills of a message,
//! mine highlighted, "who reacted" tooltip and "Remove" of an
//! admin; picker (a category or the bounded results of its
//! search, or the text of the 5 limit); emoji button and proposed
//! emojis of the composer.

use std::ops::Range;
use std::sync::Arc;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, Emoji, ErrorCode, MAX_REACTION_EMOJIS, MessageId,
};

use super::super::emoji::{EmojiCategory, symbol};
use super::super::intent::{CardTarget, HoverSpot, Intent, PointerMove, ReactIntent};
use super::super::model::{AppModel, Slot};
use super::super::reactions::{Answer, Picker, PickerTarget, Tip, TipKey};
use super::{FieldView, SuggestionView, field_view};
use crate::i18n::{ConnectionText, ReactionText};
use crate::servers::ServerId;
use crate::state::rights::ChannelAction;
use crate::state::{Chip, ServerState};

/// Action with its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionView {
    /// Text of the button or link, or of its tooltip.
    pub label: String,
    /// Click action.
    pub intent: Intent,
}

/// Reactions of a message (F206); "React" is an action of the message
/// (`actions.rs`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReactionsView {
    /// Pills, in their order: that of `history`, then of arrival.
    pub chips: Vec<ChipView>,
}

/// Pill: an emoji and the number of people (F206).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChipView {
    /// Emoji.
    pub emoji: Emoji,
    /// Nombre de personnes.
    pub count: String,
    /// I reacted: the pill is highlighted.
    pub mine: bool,
    /// Click: adds or removes my reaction (F207).
    pub toggle: Intent,
    /// The cursor enters the pill: the tooltip opens (F208).
    pub enter: Intent,
    /// Il en sort.
    pub leave: Intent,
    /// Tooltip open on this pill.
    pub tip: Option<TipView>,
}

/// Tooltip of a pill: who reacted, and "Remove" for an admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipView {
    /// Nicknames, "Loading…" before the server's response, or the failure.
    pub text: String,
    /// Each nickname of `text`, by its bytes, and the card it opens (F308).
    pub people: Vec<(Range<usize>, CardTarget)>,
    /// "Remove" (F210); absent for a member.
    pub remove: Option<ActionView>,
    /// The cursor enters the tooltip: it stays open.
    pub enter: Intent,
    /// Il en sort.
    pub leave: Intent,
}

/// Emoji picker open (F203, F206).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiPickerView {
    /// Recherche par nom.
    pub search: FieldView,
    /// Search prompt.
    pub placeholder: String,
    /// Category tabs.
    pub tabs: Vec<CategoryTabView>,
    /// What is shown under the search.
    pub content: PickerContent,
    /// "GIF" tab button, where it is allowed (F250).
    pub gif_tab: Option<super::GifTabView>,
    /// The "GIF" tab, shown in place of the emojis.
    pub gifs: Option<super::GifPickerView>,
}

/// Picker content under its search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerContent {
    /// Emoji grid: a category, or the search results.
    Grid {
        /// Changes with what is shown: the grid restarts from the top.
        key: GridKey,
        /// Emojis, in order.
        cells: Arc<[EmojiCellView]>,
    },
    /// Search without result.
    Empty(String),
    /// Message that already carries 5 different emojis (F209), in place of
    /// the grid.
    Limit(String),
}

/// What the grid shows.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GridKey {
    /// A category.
    Category(EmojiCategory),
    /// The results of this search.
    Search(String),
}

/// Tab of a category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryTabView {
    /// First emoji of the category.
    pub symbol: Emoji,
    /// Name of the category, as a tooltip.
    pub label: String,
    /// Category shown (and no search in progress).
    pub selected: bool,
    /// Click action; none when the limit replaces the grid.
    pub intent: Option<Intent>,
}

/// Grid cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiCellView {
    /// Emoji.
    pub emoji: Emoji,
    /// Short name as a tooltip (`:smile:`), or long name without a short name.
    pub name: Option<String>,
    /// Click action.
    pub intent: Intent,
}

/// Reactions of a loaded message of the displayed channel.
pub(super) fn message(
    model: &AppModel,
    state: &ServerState,
    (server, channel): (ServerId, ChannelId),
    id: MessageId,
) -> ReactionsView {
    let clears = state.may_in(channel, ChannelAction::ClearReaction);
    let chips = state
        .reactions(channel, id)
        .iter()
        .map(|chip| chip_view(model, (server, id), *chip, clears))
        .collect();
    ReactionsView { chips }
}

fn chip_view(
    model: &AppModel,
    (server, id): (ServerId, MessageId),
    chip: Chip,
    clears: bool,
) -> ChipView {
    let key = TipKey::new(server, id, chip.emoji);
    ChipView {
        emoji: chip.emoji,
        count: chip.count.to_string(),
        mine: chip.mine,
        toggle: Intent::React(ReactIntent::Toggle(id, chip.emoji)),
        enter: pointer(key, HoverSpot::Chip, PointerMove::Entered),
        leave: pointer(key, HoverSpot::Chip, PointerMove::Left),
        tip: model
            .reacting
            .open_tip(key)
            .map(|tip| tip_view(model, tip, clears)),
    }
}

fn tip_view(model: &AppModel, tip: &Tip, clears: bool) -> TipView {
    let lang = model.lang();
    let (text, people) = match &tip.answer {
        Answer::Asked { .. } => (ReactionText::Loading.text(lang), Vec::new()),
        Answer::Failed => (ReactionText::ReactorsFailed.text(lang), Vec::new()),
        Answer::Known(reactors) => {
            let named = u32::try_from(reactors.people.len()).unwrap_or(u32::MAX);
            let names: Vec<String> = reactors
                .people
                .iter()
                .map(|person| person.nickname.to_string())
                .collect();
            let others = reactors.total.saturating_sub(named);
            let (text, places) = ReactionText::reactors(&names, others, lang);
            let cards = reactors
                .people
                .iter()
                .map(|person| CardTarget::new(tip.key.server, person.user_id));
            (text, places.into_iter().zip(cards).collect())
        }
    };
    TipView {
        text,
        people,
        remove: clears.then(|| ActionView {
            label: ReactionText::Remove.text(lang),
            intent: Intent::React(ReactIntent::Clear(tip.key.message, tip.key.emoji)),
        }),
        enter: pointer(tip.key, HoverSpot::Tip, PointerMove::Entered),
        leave: pointer(tip.key, HoverSpot::Tip, PointerMove::Left),
    }
}

fn pointer(key: TipKey, spot: HoverSpot, moved: PointerMove) -> Intent {
    Intent::React(ReactIntent::Pointer(key.message, key.emoji, spot, moved))
}

/// Picker open on this channel, server online; nothing is built
/// otherwise.
pub(super) fn picker(
    model: &AppModel,
    state: &ServerState,
    place: (ServerId, ChannelId),
) -> Option<EmojiPickerView> {
    let picker = model
        .reacting
        .picker
        .as_ref()
        .filter(|open| open.place == place)?;
    if !model.slot(place.0).is_some_and(Slot::is_online) {
        return None;
    }
    let lang = model.lang();
    let limit = at_limit(state, place.1, picker);
    let tabs = EmojiCategory::ALL
        .into_iter()
        .filter_map(|category| {
            Some(CategoryTabView {
                symbol: symbol(category)?,
                label: ReactionText::Category(category).text(lang),
                selected: !picker.gifs() && !picker.searching() && picker.category() == category,
                intent: (!limit).then_some(Intent::React(ReactIntent::ShowCategory(category))),
            })
        })
        .collect();
    let gifs = picker.gifs().then(|| super::gifs::picker_gifs(model));
    let placeholder = match gifs {
        Some(_) => crate::i18n::GifLabel::Search.text(lang).to_owned(),
        None => ReactionText::Search.text(lang),
    };
    Some(EmojiPickerView {
        search: field_view(picker.search()),
        placeholder,
        tabs,
        content: content(model, picker, limit),
        gif_tab: super::gifs::gif_tab(state, picker, lang),
        gifs,
    })
}

/// Grid, no result, or limit reached for the targeted message (F209,
/// live: the view follows the state at each screen).
fn content(model: &AppModel, picker: &Picker, limit: bool) -> PickerContent {
    if limit {
        let code = ErrorCode::ReactionLimitReached;
        return PickerContent::Limit(ConnectionText::Refusal(code, model.zone).text(model.lang()));
    }
    let shown = picker.shown();
    if shown.is_empty() {
        return PickerContent::Empty(ReactionText::NoResult.text(model.lang()));
    }
    let key = if picker.searching() {
        GridKey::Search(picker.search().text().trim().to_owned())
    } else {
        GridKey::Category(picker.category())
    };
    let cells = shown
        .into_iter()
        .map(|entry| EmojiCellView {
            emoji: entry.emoji,
            name: entry.label(),
            intent: Intent::React(ReactIntent::Pick(entry.emoji)),
        })
        .collect();
    PickerContent::Grid { key, cells }
}

/// The picker targets a message that already carries 5 emojis (F209).
fn at_limit(state: &ServerState, channel: ChannelId, picker: &Picker) -> bool {
    match picker.target {
        PickerTarget::Message(id) => state.reactions(channel, id).len() >= MAX_REACTION_EMOJIS,
        PickerTarget::Draft => false,
    }
}

/// Emoji button of the composer (F203): present as soon as one can
/// write, formatting or not (F200).
pub(super) fn emoji_button(model: &AppModel, slot: &Slot) -> Option<ActionView> {
    slot.is_online().then(|| ActionView {
        label: ReactionText::EmojiButton.text(model.lang()),
        intent: Intent::React(ReactIntent::OpenForDraft),
    })
}

/// Emojis proposed for the `:name` being typed (F204), if there are
/// any: they come before the nicknames.
pub(super) fn suggestions(
    model: &AppModel,
    formatting: ChannelFormatting,
) -> Option<Vec<SuggestionView>> {
    let proposed = model.composer.emoji_proposed(formatting)?;
    let views = proposed
        .entries
        .iter()
        .enumerate()
        .map(|(index, entry)| SuggestionView {
            label: format!("{} :{}:", entry.emoji.as_str(), entry.name),
            help: None,
            selected: index == proposed.selected,
            intent: Intent::PickSuggestion(index),
        })
        .collect();
    Some(views)
}
