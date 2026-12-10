//! Pins on screen (F217 to F219): mark and pin notices of a message of the
//! thread, and the list of the right column. "Épingler" and "Désépingler"
//! are actions of the message (`actions.rs`).

use disvoice_protocol::{ChatMessage, PinState};

use super::super::intent::Intent;
use super::super::model::AppModel;
use super::super::model::pins::PinsPanel;
use super::HistoryView;
use super::excerpt::{ExcerptPart, parts};
use crate::state::ServerState;

/// Épingle d'un message du fil.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessagePinView {
    /// Le message est épinglé : il porte la marque (F219).
    pub pinned: bool,
    /// Lignes « Un message a été épinglé. » à montrer sous ce message
    /// (F219) : elles ne sont pas des messages du canal.
    pub notices: usize,
}

/// Liste des épinglés de la colonne de droite (F218).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinsView {
    /// Contenu de la liste.
    pub body: PinsBody,
    /// Bas de la liste : épinglés plus anciens à charger, en cours de
    /// chargement, ou aucun.
    pub more: HistoryView,
}

/// Contenu de la liste des épinglés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinsBody {
    /// Première page attendue.
    Loading,
    /// Aucun épinglé : « Aucun message épinglé. ».
    Empty,
    /// Première page refusée ou perdue, plus rien en route : rouvrir la
    /// liste la redemande.
    Unavailable,
    /// Épinglés, du plus récent au plus ancien.
    Items(Vec<PinItemView>),
}

/// Un épinglé de la liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinItemView {
    /// Pseudo de l'auteur.
    pub author: String,
    /// Date et heure d'envoi.
    pub time: String,
    /// Début du texte, spoilers masqués (F193).
    pub excerpt: Vec<ExcerptPart>,
    /// Action d'un clic : saut au message (F214).
    pub jump: Intent,
}

/// Épingle d'un message du fil affiché.
pub(super) fn message_pin(
    model: &AppModel,
    state: &ServerState,
    place: super::super::model::Place,
    message: &ChatMessage,
) -> MessagePinView {
    let (server, channel, _) = place;
    let pinned = message.pin == PinState::Pinned;
    let next = state.first_loaded_after(channel, message.id);
    MessagePinView {
        pinned,
        notices: model
            .side
            .pins
            .notices
            .under((server, channel), message.id, next),
    }
}

/// Liste ouverte : la première page attendue, indisponible, vide, ou ses
/// épinglés. Sans page et plus rien en route, elle est indisponible.
pub(super) fn list(model: &AppModel, panel: &PinsPanel) -> PinsView {
    let waiting = model.side.pins.waiting(panel.place());
    let list = &panel.list;
    let empty = list.messages().next().is_none();
    let body = if (!list.loaded() || empty) && waiting {
        PinsBody::Loading
    } else if !list.loaded() {
        PinsBody::Unavailable
    } else if empty {
        PinsBody::Empty
    } else {
        PinsBody::Items(
            list.messages()
                .map(|message| item(model, panel, message))
                .collect(),
        )
    };
    let more = match list.next_page() {
        Some(_) if waiting => HistoryView::Loading,
        Some(_) => HistoryView::More,
        None => HistoryView::Complete,
    };
    PinsView { body, more }
}

fn item(model: &AppModel, panel: &PinsPanel, message: &ChatMessage) -> PinItemView {
    PinItemView {
        author: message.author_nickname.to_string(),
        time: model.zone.format_in(message.created_at, model.lang()),
        excerpt: panel
            .excerpts
            .get(message.id)
            .map(parts)
            .unwrap_or_default(),
        jump: Intent::JumpToMessage(message.channel_id, message.id),
    }
}
