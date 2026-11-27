//! Modèle de l'application, sans interface ni réseau : serveurs de la barre
//! latérale, serveur et canal affichés, formulaire d'ajout, fenêtres
//! bloquantes, zone d'écriture et pagination de l'historique.
//!
//! Il reçoit les actions de l'utilisateur et les événements des serveurs,
//! et rend les effets à exécuter ([`Command`]). L'état de chaque serveur
//! (canaux, messages, non-lus) reste celui du gestionnaire, lu par
//! [`ServerStates`].

mod chat;
mod events;
mod servers;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use disvoice_protocol::ChannelId;

use super::command::{Command, Origin};
use super::composer::Composer;
use super::field_text::Revisions;
use super::form::{AddServerForm, FormStage};
use super::intent::{Field, Intent};
use super::modal::{Modal, Modals};
use super::states::ServerStates;
use super::time::TimeZoneChoice;
use crate::connection::ConnectRequest;
use crate::server_list::{SavedServer, ServerList};
use crate::servers::{ConnectionStatus, ServerId};

/// Serveur de la barre latérale et ce que l'interface en retient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) id: ServerId,
    pub(crate) saved: SavedServer,
    pub(crate) status: ConnectionStatus,
    /// Canal affiché sur ce serveur.
    pub(crate) channel: Option<ChannelId>,
    /// Canaux dont la première page d'historique a été demandée depuis la
    /// dernière synchronisation.
    fetched: HashSet<ChannelId>,
    /// Canaux dont une page d'historique est attendue.
    pub(crate) loading: HashSet<ChannelId>,
}

impl Slot {
    /// Connecté et synchronisé : requêtes possibles.
    pub(crate) fn is_online(&self) -> bool {
        self.status == ConnectionStatus::Connected
    }

    fn new(id: ServerId, saved: SavedServer, status: ConnectionStatus) -> Self {
        Self {
            id,
            saved,
            status,
            channel: None,
            fetched: HashSet::new(),
            loading: HashSet::new(),
        }
    }
}

/// État de l'interface.
#[derive(Debug, Clone)]
pub(crate) struct AppModel {
    pub(crate) saved: ServerList,
    pub(crate) slots: Vec<Slot>,
    pub(crate) selected: Option<ServerId>,
    pub(crate) form: Option<AddServerForm>,
    pub(crate) modals: Modals,
    /// Zone d'écriture du canal affiché.
    pub(crate) composer: Composer,
    /// Brouillons des autres canaux, gardés pendant qu'ils sont cachés.
    drafts: HashMap<(ServerId, ChannelId), String>,
    pub(crate) notice: Option<String>,
    pub(crate) zone: TimeZoneChoice,
    revisions: Revisions,
}

impl AppModel {
    /// Modèle au lancement, avec la liste des serveurs enregistrés (F05).
    pub(crate) fn new(saved: ServerList, zone: TimeZoneChoice) -> Self {
        Self {
            saved,
            slots: Vec::new(),
            selected: None,
            form: None,
            modals: Modals::default(),
            composer: Composer::default(),
            drafts: HashMap::new(),
            notice: None,
            zone,
            revisions: Revisions::default(),
        }
    }

    /// Connexions à ouvrir au lancement : tous les serveurs enregistrés,
    /// sans mot de passe (il est redemandé si le serveur l'exige).
    pub(crate) fn start(&self) -> Vec<Command> {
        self.saved
            .iter()
            .map(|saved| Command::Connect {
                request: ConnectRequest {
                    address: saved.address.clone(),
                    nickname: saved.nickname.clone(),
                    password: None,
                },
                origin: Origin::Saved,
            })
            .collect()
    }

    /// Applique une action de l'utilisateur. Tant qu'une fenêtre bloquante
    /// ou le formulaire d'ajout est ouvert, seules leurs actions comptent.
    pub(crate) fn handle_intent(
        &mut self,
        intent: Intent,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if !self.accepts(&intent) {
            return Vec::new();
        }
        let shown = self.current();
        let commands = self.dispatch(intent, states);
        self.shown_changed(shown);
        commands
    }

    fn dispatch(&mut self, intent: Intent, states: &dyn ServerStates) -> Vec<Command> {
        match intent {
            Intent::Edit(field, text) => {
                self.edit(field, text);
                Vec::new()
            }
            Intent::Submit(field) => self.submit(field, states),
            Intent::Cancel => self.cancel(),
            Intent::OpenAddServer => {
                self.form = Some(AddServerForm::new(&mut self.revisions));
                Vec::new()
            }
            Intent::ConfirmAddServer => self.confirm_add_server(),
            Intent::ConfirmPassword => self.confirm_password(),
            Intent::SelectServer(id) => self.select_server(id, states),
            Intent::Reconnect(id) => self.reconnect(id),
            Intent::RemoveServer(id) => self.remove_server(id),
            Intent::SelectChannel(channel) => self.select_channel(channel, states),
            Intent::LoadOlder => self.load_older(states),
            Intent::SendDraft => self.send_draft(states),
            Intent::StartEdit(id) => self.start_edit(id, states),
            Intent::DeleteMessage(id) => self.delete_message(id, states),
            Intent::TrustCertificate => self.trust_certificate(),
            Intent::RejectCertificate => self.reject_certificate(),
            Intent::DismissNotice => {
                self.notice = None;
                Vec::new()
            }
        }
    }

    /// L'action est-elle possible avec ce qui est ouvert à l'écran ?
    fn accepts(&self, intent: &Intent) -> bool {
        match (self.modals.front(), &self.form) {
            (Some(Modal::Fingerprint(_)), _) => {
                matches!(intent, Intent::TrustCertificate | Intent::RejectCertificate)
            }
            (Some(Modal::Password(_)), _) => matches!(
                intent,
                Intent::Edit(Field::PromptPassword, _)
                    | Intent::Submit(Field::PromptPassword)
                    | Intent::ConfirmPassword
                    | Intent::Cancel
            ),
            (None, Some(_)) => matches!(
                intent,
                Intent::Edit(
                    Field::Host | Field::Port | Field::Nickname | Field::Password,
                    _
                ) | Intent::Submit(Field::Host | Field::Port | Field::Nickname | Field::Password)
                    | Intent::ConfirmAddServer
                    | Intent::Cancel
            ),
            (None, None) => true,
        }
    }

    fn edit(&mut self, field: Field, text: String) {
        match field {
            Field::Composer => self.composer.edited(text),
            Field::PromptPassword => {
                if let Some(Modal::Password(prompt)) = self.modals.front_mut() {
                    prompt.password.edited(text);
                }
            }
            Field::Host | Field::Port | Field::Nickname | Field::Password => {
                if let Some(form) = self.form.as_mut()
                    && form.stage == FormStage::Editing
                {
                    form.edit(field, text);
                }
            }
        }
    }

    fn submit(&mut self, field: Field, states: &dyn ServerStates) -> Vec<Command> {
        match field {
            Field::Composer => self.send_draft(states),
            Field::PromptPassword => self.confirm_password(),
            Field::Host | Field::Port | Field::Nickname | Field::Password => {
                self.confirm_add_server()
            }
        }
    }

    /// Échap : fenêtre de mot de passe, formulaire, puis modification.
    fn cancel(&mut self) -> Vec<Command> {
        if let Some(Modal::Password(_)) = self.modals.front() {
            self.modals.pop();
            return Vec::new();
        }
        if let Some(form) = self.form.take() {
            return match form.stage {
                FormStage::Connecting(server, _) => vec![Command::Remove(server)],
                FormStage::Editing | FormStage::Submitted => Vec::new(),
            };
        }
        self.composer.cancel_edit(&mut self.revisions);
        Vec::new()
    }

    /// Après une action ou un événement : si le canal affiché a changé, son
    /// brouillon est gardé et celui du nouveau canal repris.
    fn shown_changed(&mut self, before: Option<(ServerId, ChannelId)>) {
        let after = self.current();
        if before == after {
            return;
        }
        let parked = self.composer.park(&mut self.revisions);
        if let Some(before) = before
            && !parked.is_empty()
            && self.slot(before.0).is_some()
        {
            self.drafts.insert(before, parked);
        }
        let restored = after.and_then(|after| self.drafts.remove(&after));
        self.composer
            .unpark(restored.as_deref().unwrap_or_default(), &mut self.revisions);
    }

    pub(crate) fn slot(&self, id: ServerId) -> Option<&Slot> {
        self.slots.iter().find(|slot| slot.id == id)
    }

    fn slot_mut(&mut self, id: ServerId) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.id == id)
    }

    /// Serveur affiché et son canal affiché.
    pub(crate) fn current(&self) -> Option<(ServerId, ChannelId)> {
        let slot = self.slot(self.selected?)?;
        Some((slot.id, slot.channel?))
    }

    /// Serveur en cours d'ajout par le formulaire.
    fn form_server(&self) -> Option<ServerId> {
        match &self.form.as_ref()?.stage {
            FormStage::Connecting(server, _) => Some(*server),
            FormStage::Editing | FormStage::Submitted => None,
        }
    }
}
