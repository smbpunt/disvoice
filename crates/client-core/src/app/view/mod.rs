//! Projection du modèle en écran : ce que l'interface dessine, calculé à
//! partir du modèle et de l'état des serveurs.

mod channels;
mod chat;
mod modal;
mod sidebar;
mod types;

pub use types::{
    AddServerView, AppView, ChannelGroup, ChannelItem, ChannelKindView, ChatView, ComposerView,
    ConnectionBadge, FieldView, FingerprintView, HistoryView, MainView, MessageView, ModalView,
    OfflineView, PasswordView, ServerItem, ServerView,
};

use disvoice_protocol::Role;

use super::describe;
use super::field_text::FieldText;
use super::intent::Field;
use super::model::{AppModel, Slot};
use super::states::ServerStates;
use crate::servers::ConnectionStatus;
use crate::state::ServerState;

impl AppModel {
    /// Écran à afficher.
    pub(crate) fn view(&self, states: &dyn ServerStates) -> AppView {
        let main = self.main_view(states);
        let modal = modal::view(self);
        AppView {
            servers: sidebar::items(self, states),
            focus: focus(modal.as_ref(), &main),
            main,
            modal,
            notice: self.notice.clone(),
        }
    }

    fn main_view(&self, states: &dyn ServerStates) -> MainView {
        let Some(slot) = self.selected.and_then(|id| self.slot(id)) else {
            return MainView::Empty;
        };
        let state = states.state(slot.id);
        match (&slot.status, state) {
            (ConnectionStatus::Connected | ConnectionStatus::Reconnecting { .. }, Some(state)) => {
                MainView::Server(Box::new(self.server_view(slot, state)))
            }
            (
                ConnectionStatus::Connecting
                | ConnectionStatus::Connected
                | ConnectionStatus::Reconnecting { .. }
                | ConnectionStatus::Stopped(_),
                _,
            ) => MainView::Offline(OfflineView {
                server: slot.id,
                title: sidebar::name(slot, state),
                status: describe::status(&slot.status, self.zone),
                can_reconnect: matches!(slot.status, ConnectionStatus::Stopped(_)),
            }),
        }
    }

    fn server_view(&self, slot: &Slot, state: &ServerState) -> ServerView {
        let banner = match &slot.status {
            ConnectionStatus::Reconnecting { .. } => {
                Some(describe::status(&slot.status, self.zone))
            }
            ConnectionStatus::Connecting
            | ConnectionStatus::Connected
            | ConnectionStatus::Stopped(_) => None,
        };
        let me = state
            .users()
            .iter()
            .find(|user| user.user_id == state.user_id())
            .map_or_else(
                || slot.saved.nickname.to_string(),
                |user| user.nickname.to_string(),
            );
        ServerView {
            id: slot.id,
            name: state.name().to_string(),
            banner,
            groups: channels::groups(state, slot.channel),
            chat: chat::view(self, slot, state),
            me,
            admin: state.role() == Role::Admin,
        }
    }
}

impl AppView {
    /// Texte d'un champ affiché, pour synchroniser le widget qui l'édite.
    pub fn field(&self, field: Field) -> Option<&FieldView> {
        match (field, &self.modal, &self.main) {
            (Field::Host, Some(ModalView::AddServer(form)), _) => Some(&form.host),
            (Field::Port, Some(ModalView::AddServer(form)), _) => Some(&form.port),
            (Field::Nickname, Some(ModalView::AddServer(form)), _) => Some(&form.nickname),
            (Field::Password, Some(ModalView::AddServer(form)), _) => Some(&form.password),
            (Field::PromptPassword, Some(ModalView::Password(prompt)), _) => Some(&prompt.password),
            (Field::Composer, _, MainView::Server(server)) => {
                server.chat.as_ref().map(|chat| &chat.composer.draft)
            }
            (
                Field::Host
                | Field::Port
                | Field::Nickname
                | Field::Password
                | Field::PromptPassword
                | Field::Composer,
                _,
                _,
            ) => None,
        }
    }
}

/// Champ à activer : premier champ de la fenêtre ouverte, sinon la zone
/// d'écriture si l'on peut écrire.
fn focus(modal: Option<&ModalView>, main: &MainView) -> Option<Field> {
    match (modal, main) {
        (Some(ModalView::AddServer(_)), _) => Some(Field::Host),
        (Some(ModalView::Password(_)), _) => Some(Field::PromptPassword),
        (Some(ModalView::Fingerprint(_)), _) => None,
        (None, MainView::Server(server)) => server
            .chat
            .as_ref()
            .filter(|chat| chat.composer.enabled)
            .map(|_| Field::Composer),
        (None, MainView::Empty | MainView::Offline(_)) => None,
    }
}

/// Champ du modèle tel que l'interface le reçoit.
fn field_view(field: &FieldText) -> FieldView {
    FieldView {
        text: field.text().to_owned(),
        revision: field.revision(),
    }
}

/// Compteur de non-lus affiché : rien à zéro, plafonné à « 99+ ».
fn badge(count: u64) -> Option<String> {
    match count {
        0 => None,
        1..=99 => Some(count.to_string()),
        _ => Some("99+".to_owned()),
    }
}
