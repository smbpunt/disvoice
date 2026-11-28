//! Serveurs : ajout (F01), barre latérale (F05), bascule entre serveurs
//! (F06), relance d'une connexion, retrait confirmé (F70) et fenêtres
//! bloquantes (empreinte, mot de passe).

use super::super::command::{Command, Origin};
use super::super::describe;
use super::super::form::{FormStage, parse_password};
use super::super::modal::{self, Modal};
use super::super::states::ServerStates;
use super::{AppModel, Slot};
use crate::server_list::SavedServer;
use crate::servers::{AlreadyAdded, ConnectionStatus, ServerEventKind, ServerId, StopReason};

impl AppModel {
    /// Le gestionnaire a pris en charge une connexion demandée par
    /// [`Command::Connect`].
    pub(crate) fn server_added(
        &mut self,
        saved: SavedServer,
        origin: Origin,
        result: Result<ServerId, AlreadyAdded>,
    ) {
        match (origin, result) {
            (Origin::Saved, Ok(id)) => {
                self.slots
                    .push(Slot::new(id, saved, ConnectionStatus::Connecting));
                self.selected.get_or_insert(id);
            }
            // Deux entrées de la liste ont la même adresse : impossible.
            (Origin::Saved, Err(_)) => {}
            (Origin::Form, Ok(id)) => {
                if let Some(form) = self.form.as_mut() {
                    form.stage = FormStage::Connecting(id, saved);
                }
            }
            (Origin::Form, Err(_)) => {
                if let Some(form) = self.form.as_mut() {
                    form.fail("Ce serveur est déjà dans la liste".to_owned());
                }
            }
        }
    }

    pub(super) fn confirm_add_server(&mut self) -> Vec<Command> {
        let Some(form) = self.form.as_mut() else {
            return Vec::new();
        };
        if form.stage != FormStage::Editing {
            return Vec::new();
        }
        let Some(request) = form.validate() else {
            return Vec::new();
        };
        form.stage = FormStage::Submitted;
        vec![Command::Connect {
            request,
            origin: Origin::Form,
        }]
    }

    /// Événement du serveur en cours d'ajout : il rejoint la liste une fois
    /// synchronisé, ou l'ajout échoue avec une erreur lisible.
    pub(super) fn form_event(
        &mut self,
        server: ServerId,
        kind: &ServerEventKind,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        match kind {
            ServerEventKind::Synchronized => {
                let mut commands = self.promote_form_server();
                self.ensure_channel(server, states);
                commands.extend(self.refresh_current(states));
                commands
            }
            ServerEventKind::Status(status) => self.form_status(server, status),
            ServerEventKind::Message(_) | ServerEventKind::Voice(_) => Vec::new(),
        }
    }

    fn form_status(&mut self, server: ServerId, status: &ConnectionStatus) -> Vec<Command> {
        let failure = match status {
            ConnectionStatus::Connecting | ConnectionStatus::Connected => return Vec::new(),
            ConnectionStatus::Reconnecting { cause, .. } => {
                format!("Connexion impossible : {}", describe::retry_cause(*cause))
            }
            ConnectionStatus::Stopped(reason @ StopReason::CertificateChanged { .. }) => {
                if let Some(FormStage::Connecting(_, saved)) =
                    self.form.as_ref().map(|form| &form.stage)
                    && let Some(alert) =
                        modal::for_stop(server, &saved.address, reason, &mut self.revisions)
                {
                    self.modals.push(alert);
                }
                return Vec::new();
            }
            ConnectionStatus::Stopped(reason) => describe::stop_reason(reason, self.zone),
        };
        if let Some(form) = self.form.as_mut() {
            form.fail(failure);
        }
        vec![Command::Remove(server)]
    }

    /// Le serveur ajouté par le formulaire répond : il est enregistré et
    /// affiché.
    fn promote_form_server(&mut self) -> Vec<Command> {
        let Some(form) = self.form.take() else {
            return Vec::new();
        };
        let FormStage::Connecting(id, saved) = form.stage else {
            self.form = Some(form);
            return Vec::new();
        };
        self.saved.add(saved.clone());
        self.slots
            .push(Slot::new(id, saved, ConnectionStatus::Connected));
        self.selected = Some(id);
        vec![Command::SaveServers(self.saved.clone())]
    }

    /// Nouvel état de connexion d'un serveur de la liste ; ouvre l'alerte
    /// d'empreinte ou redemande le mot de passe si besoin.
    pub(crate) fn status_changed(&mut self, id: ServerId, status: &ConnectionStatus) {
        let Some(slot) = self.slot_mut(id) else {
            return;
        };
        slot.status = status.clone();
        let address = slot.saved.address.clone();
        if let ConnectionStatus::Stopped(reason) = status
            && let Some(modal) = modal::for_stop(id, &address, reason, &mut self.revisions)
        {
            self.modals.push(modal);
        }
    }

    pub(super) fn select_server(
        &mut self,
        id: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.slot(id).is_none() {
            return Vec::new();
        }
        self.selected = Some(id);
        self.ensure_channel(id, states);
        self.refresh_current(states)
    }

    pub(super) fn reconnect(&mut self, id: ServerId) -> Vec<Command> {
        let Some(slot) = self.slot(id) else {
            return Vec::new();
        };
        let ConnectionStatus::Stopped(reason) = &slot.status else {
            return Vec::new();
        };
        let address = slot.saved.address.clone();
        let reason = reason.clone();
        if let Some(modal @ Modal::Password(_)) =
            modal::for_stop(id, &address, &reason, &mut self.revisions)
        {
            self.modals.push(modal);
            return Vec::new();
        }
        if let Some(slot) = self.slot_mut(id) {
            slot.status = ConnectionStatus::Connecting;
        }
        vec![Command::Reconnect(id)]
    }

    /// Retirer un serveur : d'abord la confirmation (F70).
    pub(super) fn ask_removal(&mut self, id: ServerId) -> Vec<Command> {
        if self.slot(id).is_some() {
            self.modals.push(Modal::ConfirmRemoval(id));
        }
        Vec::new()
    }

    /// Retrait confirmé.
    pub(super) fn confirm_removal(&mut self) -> Vec<Command> {
        match self.modals.front() {
            Some(Modal::ConfirmRemoval(id)) => {
                let id = *id;
                self.modals.pop();
                self.remove_server(id)
            }
            Some(Modal::Fingerprint(_) | Modal::Password(_)) | None => Vec::new(),
        }
    }

    fn remove_server(&mut self, id: ServerId) -> Vec<Command> {
        let Some(index) = self.slots.iter().position(|slot| slot.id == id) else {
            return Vec::new();
        };
        let slot = self.slots.remove(index);
        self.saved.remove(&slot.saved.address);
        self.modals.forget(id);
        self.drafts.retain(|(server, _), _| *server != id);
        if self.selected == Some(id) {
            self.selected = self.slots.first().map(|slot| slot.id);
        }
        vec![
            Command::Remove(id),
            Command::SaveServers(self.saved.clone()),
        ]
    }

    pub(super) fn confirm_password(&mut self) -> Vec<Command> {
        let Some(Modal::Password(prompt)) = self.modals.front_mut() else {
            return Vec::new();
        };
        let password = match parse_password(prompt.password.text()) {
            Ok(Some(password)) => password,
            Ok(None) => {
                prompt.error = Some("Indiquez le mot de passe du serveur".to_owned());
                return Vec::new();
            }
            Err(error) => {
                prompt.error = Some(error);
                return Vec::new();
            }
        };
        let server = prompt.server;
        self.modals.pop();
        if let Some(slot) = self.slot_mut(server) {
            slot.status = ConnectionStatus::Connecting;
        }
        vec![Command::ReconnectWithPassword { server, password }]
    }

    /// Alerte d'empreinte : l'utilisateur accepte le nouveau certificat.
    pub(super) fn trust_certificate(&mut self) -> Vec<Command> {
        let Some(Modal::Fingerprint(alert)) = self.modals.pop() else {
            return Vec::new();
        };
        if let Some(slot) = self.slot_mut(alert.server) {
            slot.status = ConnectionStatus::Connecting;
        }
        vec![Command::TrustCertificate {
            server: alert.server,
            presented: alert.presented,
        }]
    }

    /// Alerte d'empreinte : l'utilisateur refuse ; la connexion reste
    /// bloquée (ou l'ajout échoue).
    pub(super) fn reject_certificate(&mut self) -> Vec<Command> {
        let Some(Modal::Fingerprint(alert)) = self.modals.pop() else {
            return Vec::new();
        };
        if self.form_server() != Some(alert.server) {
            return Vec::new();
        }
        if let Some(form) = self.form.as_mut() {
            form.fail("Certificat refusé : le serveur n'a pas été ajouté".to_owned());
        }
        vec![Command::Remove(alert.server)]
    }
}
