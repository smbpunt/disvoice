//! Serveurs : ajout (F01), lien d'invitation (F104 à F107), liste des
//! serveurs ajoutés (F05), bascule entre serveurs (F06), relance d'une connexion, retrait
//! confirmé (F70) et fenêtres bloquantes (empreinte, mot de passe).

use super::super::command::{Command, Origin};
use super::super::form::{AddServerForm, FormStage, link_error, parse_password};
use super::super::modal::{self, FingerprintAlert, Modal};
use super::super::states::ServerStates;
use super::{AppModel, Screen, Slot};
use crate::i18n::{ConnectionText, ServersLabel, ServersText, Translated};
use crate::invite::Invite;
use crate::known_servers::{PinCheck, check_pin};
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
                // Le client s'ouvre sur l'accueil (F150) : rien n'est
                // affiché d'office.
                self.slots
                    .push(Slot::new(id, saved, ConnectionStatus::Connecting));
            }
            // Deux entrées de la liste ont la même adresse : impossible.
            (Origin::Saved, Err(_)) => {}
            (Origin::Form, Ok(id)) => {
                if let Some(form) = self.form.as_mut() {
                    form.stage = FormStage::Connecting(id, saved);
                }
            }
            (Origin::Form, Err(_)) => {
                let text = ServersLabel::AlreadyListed.text(self.lang());
                if let Some(form) = self.form.as_mut() {
                    form.fail(text.to_owned());
                }
            }
        }
    }

    /// Validation du formulaire. Un lien collé (F106) vers un serveur déjà
    /// listé suit la règle du lien cliqué (F107), sans exiger le reste du
    /// formulaire : le serveur est ouvert, avec l'alerte si l'empreinte
    /// diffère, sans rien ajouter.
    pub(super) fn confirm_add_server(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        let Some(form) = self.form.as_ref() else {
            return Vec::new();
        };
        if form.stage != FormStage::Editing {
            return Vec::new();
        }
        if let Some(invite) = form.invite.clone()
            && let Some(server) = self.listed(&invite)
        {
            self.form = None;
            return self.open_listed(server, &invite, states);
        }
        let lang = self.lang();
        let Some(form) = self.form.as_mut() else {
            return Vec::new();
        };
        let Some(validated) = form.validate_in(lang) else {
            return Vec::new();
        };
        form.stage = FormStage::Submitted;
        vec![Command::Connect {
            request: validated.request,
            origin: Origin::Form,
            pin: validated.pin,
        }]
    }

    /// Lien d'invitation cliqué (F105, F107). Rien n'est ajouté ni
    /// contacté ici : un nouveau serveur ouvre le formulaire prérempli, à
    /// valider ; un serveur de la liste est affiché, avec l'alerte
    /// d'empreinte si le lien en porte une autre que celle connue, qui est
    /// gardée. Une fenêtre ouverte ou un ajout déjà saisi ne sont jamais
    /// remplacés : le lien est ignoré, avec une notice.
    pub(super) fn open_invite(&mut self, text: &str, states: &dyn ServerStates) -> Vec<Command> {
        let invite = match text.parse::<Invite>() {
            Ok(invite) => invite,
            Err(error) => {
                self.notice = Some(Translated::new(|lang| link_error(error, lang)));
                return Vec::new();
            }
        };
        let typed = self.form.as_ref().is_some_and(|form| !form.is_blank());
        if self.modals.front().is_some() || typed {
            self.notice = Some(Translated::new(|lang| {
                ServersLabel::InviteIgnored.text(lang).to_owned()
            }));
            return Vec::new();
        }
        self.close_panel();
        match self.listed(&invite) {
            Some(server) => {
                self.form = None;
                self.open_listed(server, &invite, states)
            }
            None => {
                self.form = Some(AddServerForm::from_invite(invite, &mut self.revisions));
                Vec::new()
            }
        }
    }

    /// Serveur de la liste à l'adresse du lien.
    fn listed(&self, invite: &Invite) -> Option<ServerId> {
        self.slots
            .iter()
            .find(|slot| slot.saved.address == *invite.address())
            .map(|slot| slot.id)
    }

    /// Ouvre un serveur de la liste désigné par un lien ; l'alerte
    /// s'affiche si le lien porte une autre empreinte que celle connue,
    /// qui est gardée (F107).
    fn open_listed(
        &mut self,
        server: ServerId,
        invite: &Invite,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let address = invite.address().clone();
        if let PinCheck::Mismatch {
            expected,
            presented,
        } = check_pin(states.pinned(&address), invite.fingerprint())
        {
            self.modals.push(Modal::InviteMismatch(FingerprintAlert {
                server,
                address,
                expected,
                presented,
            }));
        }
        self.select_server(server, states)
    }

    /// Le lien d'invitation vient d'être copié par l'interface (F104).
    pub(super) fn invite_copied(&mut self) -> Vec<Command> {
        self.notice = Some(Translated::new(|lang| {
            ServersLabel::InviteCopied.text(lang).to_owned()
        }));
        Vec::new()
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
        let lang = self.lang();
        let failure = match status {
            ConnectionStatus::Connecting | ConnectionStatus::Connected => return Vec::new(),
            ConnectionStatus::Reconnecting { cause, .. } => {
                ServersText::ConnectFailed(*cause).text(lang)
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
            ConnectionStatus::Stopped(reason) => {
                ConnectionText::Stopped(reason.clone(), self.zone).text(lang)
            }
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
        self.screen = Screen::Server(id);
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

    /// Ouvre le formulaire d'ajout d'un serveur (F01).
    pub(super) fn open_add_server(&mut self) -> Vec<Command> {
        self.form = Some(AddServerForm::new(&mut self.revisions));
        Vec::new()
    }

    /// Ouvre ou ferme le menu sur le nom du serveur affiché, une fois son
    /// état connu (F65).
    pub(super) fn toggle_server_menu(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        self.server_menu = match self.server_menu {
            Some(_) => None,
            None => self.selected().filter(|id| states.state(*id).is_some()),
        };
        Vec::new()
    }

    pub(super) fn select_server(
        &mut self,
        id: ServerId,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        if self.slot(id).is_none() {
            return Vec::new();
        }
        self.screen = Screen::Server(id);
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
            Some(Modal::Fingerprint(_) | Modal::InviteMismatch(_) | Modal::Password(_)) | None => {
                Vec::new()
            }
        }
    }

    fn remove_server(&mut self, id: ServerId) -> Vec<Command> {
        let Some(index) = self.slots.iter().position(|slot| slot.id == id) else {
            return Vec::new();
        };
        let slot = self.slots.remove(index);
        self.saved.remove(&slot.saved.address);
        self.modals.forget(id);
        self.alerts.forget(id);
        self.drafts.retain(|(server, _), _| *server != id);
        // Le serveur affiché est retiré : retour à l'accueil (F164).
        if self.selected() == Some(id) {
            self.open_home();
        }
        let mut commands = vec![
            Command::Remove(id),
            Command::SaveServers(self.saved.clone()),
        ];
        // Le serveur retiré disparaît aussi du rangement (F179).
        if self.shelf.library.forget(&slot.saved.address) {
            commands.push(self.save_library());
        }
        commands
    }

    pub(super) fn confirm_password(&mut self) -> Vec<Command> {
        let lang = self.lang();
        let Some(Modal::Password(prompt)) = self.modals.front_mut() else {
            return Vec::new();
        };
        let password = match parse_password(prompt.password.text(), lang) {
            Ok(Some(password)) => password,
            Ok(None) => {
                prompt.error = Some(Translated::new(|lang| {
                    ServersLabel::PasswordMissing.text(lang).to_owned()
                }));
                return Vec::new();
            }
            Err(_) => {
                prompt.error = Some(Translated::new(|lang| {
                    ServersLabel::PasswordInvalid.text(lang).to_owned()
                }));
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
        let text = ServersLabel::CertificateRefused.text(self.lang());
        if let Some(form) = self.form.as_mut() {
            form.fail(text.to_owned());
        }
        vec![Command::Remove(alert.server)]
    }
}
