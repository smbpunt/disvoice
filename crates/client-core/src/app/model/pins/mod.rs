//! Messages épinglés (F217 à F219), côté modèle : liste ouverte dans la
//! colonne de droite et ses pages, actions « Épingler » et « Désépingler »,
//! refus, et lignes d'épinglage du fil. Ce qui est lisible est décidé par
//! le serveur : la liste ne montre que ce qu'il rend ou annonce.

mod events;
mod notices;
mod sync;

use std::collections::HashMap;

use disvoice_protocol::{ChannelId, ClientMessage, ErrorCode, HistoryMode, MessageId, PinState};

use super::super::command::{Command, Purpose};
use super::super::intent::PinIntent;
use super::super::states::ServerStates;
use super::bodies::excerpts::Excerpts;
use super::side::Side;
use super::{AppModel, Slot};
use crate::i18n::{ConnectionText, PinsLabel, PinsText, Translated};
use crate::servers::{RequestError, ServerId};
use crate::state::{PinCursor, PinList, PinRequests};
use notices::PinNotices;

/// Liste des épinglés d'un chat, ouverte dans la colonne de droite (F218).
#[derive(Debug, Clone)]
pub(crate) struct PinsPanel {
    server: ServerId,
    channel: ChannelId,
    pub(crate) list: PinList,
    /// Réglage d'historique du canal à la dernière demande : s'il change,
    /// ce que le lecteur peut lire change, la liste est redemandée (F55).
    history: Option<HistoryMode>,
    /// Un changement est arrivé pendant qu'une page était en route : la
    /// première page sera redemandée à son arrivée ou à son refus.
    reload_due: bool,
    pub(crate) excerpts: Excerpts,
}

impl PinsPanel {
    /// Serveur et canal de la liste.
    pub(crate) fn place(&self) -> (ServerId, ChannelId) {
        (self.server, self.channel)
    }
}

/// Ce que le modèle retient des épinglés hors de la liste ouverte.
#[derive(Debug, Clone, Default)]
pub(crate) struct PinMemory {
    /// Pages demandées et pas encore reçues, par connexion.
    requests: HashMap<ServerId, PinRequests>,
    /// Lignes d'épinglage du fil affiché (F219).
    pub(crate) notices: PinNotices,
}

impl PinMemory {
    /// Le fil affiché a changé, ou sa fenêtre est remplacée (saut, retour
    /// aux derniers messages, rechargement) : plus aucune ligne.
    pub(in super::super) fn thread_changed(&mut self) {
        self.notices.clear();
    }

    /// Une page est-elle attendue pour ce canal de ce serveur ?
    pub(crate) fn waiting(&self, (server, channel): (ServerId, ChannelId)) -> bool {
        self.requests
            .get(&server)
            .is_some_and(|requests| requests.waiting(channel))
    }
}

impl AppModel {
    /// Action sur les épinglés du canal affiché (F217, F218).
    pub(super) fn pins_intent(
        &mut self,
        action: PinIntent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match action {
            PinIntent::Toggle => self.toggle_pins(states),
            PinIntent::More => self.more_pins(),
            PinIntent::Pin(id) => self.set_pin(id, PinState::Pinned),
            PinIntent::Unpin(id) => self.set_pin(id, PinState::Unpinned),
        }
    }

    /// Bouton de l'en-tête : la liste du chat affiché s'ouvre à la place
    /// des membres et ses épinglés les plus récents sont demandés ; ouverte,
    /// elle se ferme (F218). Rouverte après un échec, elle est redemandée.
    fn toggle_pins(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if self.side.shown.pins().is_some() {
            self.side.shown = Side::Members;
            return Vec::new();
        }
        let Some((server, channel)) = self.chat_shown(states) else {
            return Vec::new();
        };
        self.side.shown = Side::Pins(Box::new(PinsPanel {
            server,
            channel,
            list: PinList::default(),
            history: states
                .state(server)
                .and_then(|state| state.channel_history(channel)),
            reload_due: false,
            excerpts: Excerpts::default(),
        }));
        self.request_pins(None).into_iter().collect()
    }

    /// Épinglés plus anciens que ceux de la liste, s'il en reste et
    /// qu'aucune page n'est attendue.
    fn more_pins(&mut self) -> Vec<Command> {
        let Some(panel) = self.side.shown.pins() else {
            return Vec::new();
        };
        match panel.list.next_page() {
            Some(oldest) if !self.side.pins.waiting(panel.place()) => {
                self.request_pins(Some(oldest)).into_iter().collect()
            }
            Some(_) | None => Vec::new(),
        }
    }

    /// Demande une page de la liste ouverte, serveur connecté. Une
    /// première page partie maintenant tient compte de tout changement
    /// déjà annoncé : plus de redemande due.
    pub(super) fn request_pins(&mut self, cursor: PinCursor) -> Option<Command> {
        let (server, channel) = self.side.shown.pins()?.place();
        if !self.slot(server).is_some_and(Slot::is_online) {
            return None;
        }
        if let (None, Some(panel)) = (cursor, self.side.shown.pins_mut()) {
            panel.reload_due = false;
        }
        let requests = self.side.pins.requests.entry(server).or_default();
        requests.sent(channel, cursor);
        Some(Command::Request {
            server,
            message: ClientMessage::FetchPins {
                channel_id: channel,
                before: cursor,
            },
            purpose: Purpose::Pins(channel, cursor),
        })
    }

    /// « Épingler » ou « Désépingler » un message du canal affiché
    /// (F217). Le bouton n'est montré qu'aux admins, mais c'est le serveur
    /// qui juge : rien n'est refusé ici, pas même un 51ᵉ épinglé.
    fn set_pin(&mut self, message_id: MessageId, pin: PinState) -> Vec<Command> {
        let Some((server, _)) = self.current() else {
            return Vec::new();
        };
        if !self.slot(server).is_some_and(Slot::is_online) {
            return Vec::new();
        }
        let message = match pin {
            PinState::Pinned => ClientMessage::PinMessage { message_id },
            PinState::Unpinned => ClientMessage::UnpinMessage { message_id },
        };
        vec![Command::Request {
            server,
            message,
            purpose: Purpose::Pin(pin),
        }]
    }

    /// Refus d'une requête des épinglés : la limite de F217 avec son
    /// texte, les autres avec leur raison. Une page refusée n'est plus
    /// attendue ; la liste, si elle attendait sa première page, dit
    /// qu'elle est indisponible.
    pub(super) fn pins_refused(
        &mut self,
        server: ServerId,
        purpose: &Purpose,
        error: &RequestError,
    ) -> Vec<Command> {
        let zone = self.zone;
        let reason = |lang| ConnectionText::Request(error.clone(), zone).text(lang);
        let (notice, commands) = match (purpose, error) {
            (Purpose::Pin(_), RequestError::Rejected(ErrorCode::PinLimitReached)) => (
                Translated::new(|lang| PinsLabel::LimitReached.text(lang).to_owned()),
                Vec::new(),
            ),
            (Purpose::Pin(PinState::Pinned), _) => (
                Translated::new(|lang| PinsText::PinFailed(reason(lang)).text(lang)),
                Vec::new(),
            ),
            (Purpose::Pin(PinState::Unpinned), _) => (
                Translated::new(|lang| PinsText::UnpinFailed(reason(lang)).text(lang)),
                Vec::new(),
            ),
            (Purpose::Pins(channel, cursor), _) => {
                let commands = self.page_refused(server, (*channel, *cursor), error);
                let shown = self.side.shown.pins().map(PinsPanel::place);
                if shown != Some((server, *channel)) {
                    return commands;
                }
                let notice = Translated::new(|lang| PinsText::ListFailed(reason(lang)).text(lang));
                (notice, commands)
            }
            (_, _) => return Vec::new(),
        };
        self.notice = Some(notice);
        commands
    }

    /// Tire les extraits des épinglés de la liste ouverte, avant chaque
    /// écran publié (F193, F200).
    pub(super) fn sync_pin_excerpts(&mut self, states: &dyn ServerStates) {
        let Some(panel) = self.side.shown.pins_mut() else {
            return;
        };
        let formatting = states.state(panel.server).and_then(|state| {
            state
                .channels()
                .iter()
                .find(|info| info.id == panel.channel)
                .map(|info| info.formatting)
        });
        if let Some(formatting) = formatting {
            panel.excerpts.sync(
                formatting,
                panel
                    .list
                    .messages()
                    .map(|message| (message.id, message.body.as_str())),
            );
        }
    }
}
