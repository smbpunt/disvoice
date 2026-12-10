//! Emojis et réactions à l'écran (F203 à F210) : pastilles d'un message,
//! la mienne en avant, infobulle « qui a réagi » et « Retirer » d'un
//! admin ; sélecteur (une catégorie ou les résultats bornés de sa
//! recherche, ou le texte de la limite à 5) ; bouton emoji et emojis
//! proposés de la zone d'écriture.

use std::sync::Arc;

use disvoice_protocol::{
    ChannelFormatting, ChannelId, Emoji, ErrorCode, MAX_REACTION_EMOJIS, MessageId, Role,
};

use super::super::emoji::{EmojiCategory, symbol};
use super::super::intent::{HoverSpot, Intent, PointerMove, ReactIntent};
use super::super::model::{AppModel, Slot};
use super::super::reactions::{Answer, Picker, PickerTarget, Tip, TipKey};
use super::{FieldView, SuggestionView, field_view};
use crate::i18n::{ConnectionText, ReactionText};
use crate::servers::ServerId;
use crate::state::{Chip, ServerState};

/// Action avec son texte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionView {
    /// Texte du bouton ou du lien, ou de son infobulle.
    pub label: String,
    /// Action d'un clic.
    pub intent: Intent,
}

/// Réactions d'un message (F206).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReactionsView {
    /// Pastilles, dans leur ordre : celui de `history`, puis d'arrivée.
    pub chips: Vec<ChipView>,
    /// « Réagir », visible au survol du message ; absent hors ligne.
    pub react: Option<ActionView>,
}

/// Pastille : un emoji et le nombre de personnes (F206).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChipView {
    /// Emoji.
    pub emoji: Emoji,
    /// Nombre de personnes.
    pub count: String,
    /// J'ai réagi : la pastille est mise en avant.
    pub mine: bool,
    /// Clic : ajoute ou retire ma réaction (F207).
    pub toggle: Intent,
    /// Le curseur entre sur la pastille : l'infobulle s'ouvre (F208).
    pub enter: Intent,
    /// Il en sort.
    pub leave: Intent,
    /// Infobulle ouverte sur cette pastille.
    pub tip: Option<TipView>,
}

/// Infobulle d'une pastille : qui a réagi, et « Retirer » pour un admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TipView {
    /// Pseudos, « Chargement… » avant la réponse du serveur, ou l'échec.
    pub text: String,
    /// « Retirer » (F210) ; absent pour un membre.
    pub remove: Option<ActionView>,
    /// Le curseur entre sur l'infobulle : elle reste ouverte.
    pub enter: Intent,
    /// Il en sort.
    pub leave: Intent,
}

/// Sélecteur d'emojis ouvert (F203, F206).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiPickerView {
    /// Recherche par nom.
    pub search: FieldView,
    /// Invite de la recherche.
    pub placeholder: String,
    /// Onglets des catégories.
    pub tabs: Vec<CategoryTabView>,
    /// Ce qui est montré sous la recherche.
    pub content: PickerContent,
}

/// Contenu du sélecteur sous sa recherche.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickerContent {
    /// Grille d'emojis : une catégorie, ou les résultats de la recherche.
    Grid {
        /// Change avec ce qui est montré : la grille repart du haut.
        key: GridKey,
        /// Emojis, dans l'ordre.
        cells: Arc<[EmojiCellView]>,
    },
    /// Recherche sans résultat.
    Empty(String),
    /// Message qui porte déjà 5 emojis différents (F209), à la place de
    /// la grille.
    Limit(String),
}

/// Ce que montre la grille.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GridKey {
    /// Une catégorie.
    Category(EmojiCategory),
    /// Les résultats de cette recherche.
    Search(String),
}

/// Onglet d'une catégorie.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryTabView {
    /// Premier emoji de la catégorie.
    pub symbol: Emoji,
    /// Nom de la catégorie, en infobulle.
    pub label: String,
    /// Catégorie montrée (et pas de recherche en cours).
    pub selected: bool,
    /// Action d'un clic ; aucune quand la limite remplace la grille.
    pub intent: Option<Intent>,
}

/// Case de la grille.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmojiCellView {
    /// Emoji.
    pub emoji: Emoji,
    /// Nom court en infobulle (`:smile:`), ou nom long sans nom court.
    pub name: Option<String>,
    /// Action d'un clic.
    pub intent: Intent,
}

/// Réactions d'un message chargé du canal affiché.
pub(super) fn message(
    model: &AppModel,
    state: &ServerState,
    (server, channel): (ServerId, ChannelId),
    id: MessageId,
) -> ReactionsView {
    let online = model.slot(server).is_some_and(Slot::is_online);
    let admin = state.role() == Role::Admin;
    let chips = state
        .reactions(channel, id)
        .iter()
        .map(|chip| chip_view(model, (server, id), *chip, admin))
        .collect();
    ReactionsView {
        chips,
        react: online.then(|| ActionView {
            label: ReactionText::React.text(model.lang()),
            intent: Intent::React(ReactIntent::OpenForMessage(id)),
        }),
    }
}

fn chip_view(
    model: &AppModel,
    (server, id): (ServerId, MessageId),
    chip: Chip,
    admin: bool,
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
            .map(|tip| tip_view(model, tip, admin)),
    }
}

fn tip_view(model: &AppModel, tip: &Tip, admin: bool) -> TipView {
    let lang = model.lang();
    let text = match &tip.answer {
        Answer::Asked { .. } => ReactionText::Loading.text(lang),
        Answer::Failed => ReactionText::ReactorsFailed.text(lang),
        Answer::Known(reactors) => {
            let named = u32::try_from(reactors.names.len()).unwrap_or(u32::MAX);
            ReactionText::Reactors {
                names: reactors.names.clone(),
                others: reactors.total.saturating_sub(named),
            }
            .text(lang)
        }
    };
    TipView {
        text,
        remove: admin.then(|| ActionView {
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

/// Sélecteur ouvert sur ce canal, serveur en ligne ; rien n'est construit
/// sinon.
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
                selected: !picker.searching() && picker.category() == category,
                intent: (!limit).then_some(Intent::React(ReactIntent::ShowCategory(category))),
            })
        })
        .collect();
    Some(EmojiPickerView {
        search: field_view(picker.search()),
        placeholder: ReactionText::Search.text(lang),
        tabs,
        content: content(model, picker, limit),
    })
}

/// Grille, aucun résultat, ou limite atteinte pour le message visé (F209,
/// en direct : la vue suit l'état à chaque écran).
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

/// Le sélecteur vise un message qui porte déjà 5 emojis (F209).
fn at_limit(state: &ServerState, channel: ChannelId, picker: &Picker) -> bool {
    match picker.target {
        PickerTarget::Message(id) => state.reactions(channel, id).len() >= MAX_REACTION_EMOJIS,
        PickerTarget::Draft => false,
    }
}

/// Bouton emoji de la zone d'écriture (F203) : présent dès qu'on peut
/// écrire, mise en forme ou non (F200).
pub(super) fn emoji_button(model: &AppModel, slot: &Slot) -> Option<ActionView> {
    slot.is_online().then(|| ActionView {
        label: ReactionText::EmojiButton.text(model.lang()),
        intent: Intent::React(ReactIntent::OpenForDraft),
    })
}

/// Emojis proposés pour le nom `:nom` en cours de frappe (F204), s'il y en
/// a : ils passent devant les pseudos.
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
            selected: index == proposed.selected,
            intent: Intent::PickSuggestion(index),
        })
        .collect();
    Some(views)
}
