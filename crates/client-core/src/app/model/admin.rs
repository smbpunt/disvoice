//! Menu d'administration (F13, F26, F40–F41, F57, F73, F119) : visible des seuls admins
//! (décidé ici à partir du rôle), il traduit les formulaires en requêtes.
//! Le serveur reste seul juge : ses refus s'affichent dans le menu.

use disvoice_protocol::{
    CategoryName, ChannelId, ChannelName, ChannelType, ClientMessage, Role, ServerName,
    ServerPassword,
};

use super::super::command::{Command, Purpose};
use super::super::field_text::{FieldText, Revisions};
use super::super::intent::{AdminIntent, AdminTarget, Step};
use super::super::panels::Panel;
use super::super::panels::admin::{
    AdminPanel, Pending, ban_duration, moved, next_category, step_bitrate,
};
use super::super::states::ServerStates;
use super::super::view::ChannelKindView;
use super::AppModel;
use crate::state::ServerState;

/// Requête d'administration et sa description, pour expliquer un refus.
type Request = (ClientMessage, &'static str);

impl AppModel {
    pub(super) fn admin(&mut self, action: AdminIntent, states: &dyn ServerStates) -> Vec<Command> {
        if action == AdminIntent::Open {
            self.open_admin(states);
            return Vec::new();
        }
        let Some(Panel::Admin(panel)) = self.panel.as_mut() else {
            return Vec::new();
        };
        let Some(state) = states.state(panel.server) else {
            panel.error = Some("Pas connecté au serveur".to_owned());
            return Vec::new();
        };
        panel.error = None;
        let server = panel.server;
        apply(panel, action, state, &mut self.revisions)
            .map(|(message, label)| Command::Request {
                server,
                message,
                purpose: Purpose::Admin(label),
            })
            .into_iter()
            .collect()
    }

    /// Ouvre le menu du serveur affiché, pour un admin seulement (F40).
    fn open_admin(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.selected else {
            return;
        };
        let Some(state) = states.state(server) else {
            return;
        };
        if state.role() == Role::Admin {
            let panel = AdminPanel::new(server, state.name(), &mut self.revisions);
            self.panel = Some(Panel::Admin(Box::new(panel)));
        }
    }

    /// Refus du serveur (`forbidden`, `invalid_state`, `not_found`…).
    pub(super) fn admin_failed(&mut self, label: &str, reason: String) {
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) => panel.error = Some(format!("{label} : {reason}")),
            Some(_) | None => self.notice = Some(format!("{label} : {reason}")),
        }
    }
}

fn apply(
    panel: &mut AdminPanel,
    action: AdminIntent,
    state: &ServerState,
    revisions: &mut Revisions,
) -> Option<Request> {
    match action {
        AdminIntent::Open
        | AdminIntent::ShowTab(_)
        | AdminIntent::SetNewChannelKind(_)
        | AdminIntent::SetNewChannelCategory(_)
        | AdminIntent::StartRename(_)
        | AdminIntent::Delete(_)
        | AdminIntent::Kick(_)
        | AdminIntent::StartBan(_)
        | AdminIntent::SelectBan(_) => {
            prepare(panel, action, state, revisions);
            None
        }
        AdminIntent::CreateCategory => create_category(panel, revisions),
        AdminIntent::CreateChannel => create_channel(panel, state, revisions),
        AdminIntent::ConfirmRename => rename(panel),
        AdminIntent::Move(target, step) => move_target(state, target, step),
        AdminIntent::MoveToNextCategory(channel) => move_to_next_category(state, channel),
        AdminIntent::Confirm => confirm(panel),
        AdminIntent::StepBitrate(channel_id, step) => {
            let bitrate = step_bitrate(state.channel_bitrate(channel_id)?, step)?;
            let message = ClientMessage::SetChannelBitrate {
                channel_id,
                bitrate,
            };
            Some((message, "Débit du canal"))
        }
        AdminIntent::SetChannelHistory(channel_id, history) => Some((
            ClientMessage::SetChannelHistory {
                channel_id,
                history,
            },
            "Historique du canal",
        )),
        AdminIntent::SetChannelAudience(channel_id, audience) => Some((
            ClientMessage::SetChannelAudience {
                channel_id,
                audience,
            },
            "Accès au canal",
        )),
        AdminIntent::SetChannelShare(channel_id, share) => Some((
            ClientMessage::SetChannelShare { channel_id, share },
            "Droit de partager l'écran",
        )),
        AdminIntent::ConfirmBan => ban(panel),
        AdminIntent::SetRole(user_id, role) => Some((
            ClientMessage::SetRole { user_id, role },
            "Changement de rôle",
        )),
        AdminIntent::RenameServer => rename_server(panel),
        AdminIntent::SetPassword => set_password(panel, revisions),
        AdminIntent::MakePublic => {
            let message = ClientMessage::SetServerPassword { password: None };
            Some((message, "Suppression du mot de passe"))
        }
    }
}

/// Actions qui préparent le formulaire sans rien envoyer.
fn prepare(
    panel: &mut AdminPanel,
    action: AdminIntent,
    state: &ServerState,
    revisions: &mut Revisions,
) {
    match action {
        AdminIntent::ShowTab(tab) => {
            panel.tab = tab;
            panel.cancel();
        }
        AdminIntent::SetNewChannelKind(kind) => panel.new_kind = kind,
        AdminIntent::SetNewChannelCategory(category) => panel.new_parent = category,
        AdminIntent::StartRename(target) => {
            panel.rename =
                name_of(state, target).map(|name| (target, FieldText::written(&name, revisions)));
        }
        AdminIntent::Delete(target) => {
            panel.pending = name_of(state, target).map(|_| Pending::Delete(target));
        }
        AdminIntent::Kick(user) => panel.pending = Some(Pending::Kick(user)),
        AdminIntent::StartBan(user) => panel.start_ban(user, revisions),
        AdminIntent::SelectBan(choice) => {
            if let Some(ban) = panel.ban.as_mut() {
                ban.choice = choice;
                ban.error = None;
            }
        }
        AdminIntent::Open
        | AdminIntent::CreateCategory
        | AdminIntent::CreateChannel
        | AdminIntent::ConfirmRename
        | AdminIntent::Move(..)
        | AdminIntent::MoveToNextCategory(_)
        | AdminIntent::Confirm
        | AdminIntent::StepBitrate(..)
        | AdminIntent::SetChannelHistory(..)
        | AdminIntent::SetChannelAudience(..)
        | AdminIntent::SetChannelShare(..)
        | AdminIntent::ConfirmBan
        | AdminIntent::SetRole(..)
        | AdminIntent::RenameServer
        | AdminIntent::SetPassword
        | AdminIntent::MakePublic => {}
    }
}

fn create_category(panel: &mut AdminPanel, revisions: &mut Revisions) -> Option<Request> {
    let Ok(name) = CategoryName::new(panel.new_category.text().trim()) else {
        panel.error = Some(NAME_RULE.to_owned());
        return None;
    };
    panel.new_category.write("", revisions);
    Some((
        ClientMessage::CreateCategory { name },
        "Création de la catégorie",
    ))
}

fn create_channel(
    panel: &mut AdminPanel,
    state: &ServerState,
    revisions: &mut Revisions,
) -> Option<Request> {
    let Ok(name) = ChannelName::new(panel.new_channel.text().trim()) else {
        panel.error = Some(NAME_RULE.to_owned());
        return None;
    };
    let category_id = panel
        .new_parent
        .filter(|id| state.categories().iter().any(|category| category.id == *id));
    let channel_type = match panel.new_kind {
        ChannelKindView::Text => ChannelType::Text,
        ChannelKindView::Voice => ChannelType::Voice,
    };
    panel.new_channel.write("", revisions);
    let message = ClientMessage::CreateChannel {
        category_id,
        name,
        channel_type,
    };
    Some((message, "Création du canal"))
}

/// Règle commune des noms de catégorie et de canal.
const NAME_RULE: &str = "Le nom fait de 1 à 64 caractères, sur une ligne";

fn rename(panel: &mut AdminPanel) -> Option<Request> {
    let (target, text) = panel.rename.as_ref()?;
    let text = text.text().trim();
    let message = match *target {
        AdminTarget::Category(category_id) => {
            CategoryName::new(text).map(|name| ClientMessage::RenameCategory { category_id, name })
        }
        AdminTarget::Channel(channel_id) => {
            ChannelName::new(text).map(|name| ClientMessage::RenameChannel { channel_id, name })
        }
    };
    let Ok(message) = message else {
        panel.error = Some(NAME_RULE.to_owned());
        return None;
    };
    panel.rename = None;
    Some((message, "Renommage"))
}

/// Nom actuel d'une catégorie ou d'un canal ; `None` s'il n'existe plus.
fn name_of(state: &ServerState, target: AdminTarget) -> Option<String> {
    match target {
        AdminTarget::Category(id) => state
            .categories()
            .iter()
            .find(|category| category.id == id)
            .map(|category| category.name.to_string()),
        AdminTarget::Channel(id) => state
            .channels()
            .iter()
            .find(|channel| channel.id == id)
            .map(|channel| channel.name.to_string()),
    }
}

/// Monte ou descend parmi les voisins : les catégories entre elles, un
/// canal parmi ceux de sa catégorie.
fn move_target(state: &ServerState, target: AdminTarget, step: Step) -> Option<Request> {
    match target {
        AdminTarget::Category(category_id) => {
            let categories = state.categories();
            let index = categories.iter().position(|c| c.id == category_id)?;
            let position = moved(index, categories.len(), step)?;
            let message = ClientMessage::MoveCategory {
                category_id,
                position,
            };
            Some((message, "Déplacement de la catégorie"))
        }
        AdminTarget::Channel(channel_id) => {
            let channel = state.channels().iter().find(|c| c.id == channel_id)?;
            let siblings: Vec<ChannelId> = state
                .channels()
                .iter()
                .filter(|other| other.category_id == channel.category_id)
                .map(|other| other.id)
                .collect();
            let index = siblings.iter().position(|id| *id == channel_id)?;
            let position = moved(index, siblings.len(), step)?;
            let message = ClientMessage::MoveChannel {
                channel_id,
                category_id: channel.category_id,
                position,
            };
            Some((message, "Déplacement du canal"))
        }
    }
}

/// Range un canal à la fin de la catégorie suivante.
fn move_to_next_category(state: &ServerState, channel_id: ChannelId) -> Option<Request> {
    let channel = state.channels().iter().find(|c| c.id == channel_id)?;
    let category_id = next_category(channel.category_id, state.categories());
    let count = state
        .channels()
        .iter()
        .filter(|other| other.category_id == category_id)
        .count();
    let message = ClientMessage::MoveChannel {
        channel_id,
        category_id,
        position: disvoice_protocol::Position(u32::try_from(count).ok()?),
    };
    Some((message, "Déplacement du canal"))
}

fn confirm(panel: &mut AdminPanel) -> Option<Request> {
    let request = match panel.pending.take()? {
        Pending::Delete(AdminTarget::Category(category_id)) => (
            ClientMessage::DeleteCategory { category_id },
            "Suppression de la catégorie",
        ),
        Pending::Delete(AdminTarget::Channel(channel_id)) => (
            ClientMessage::DeleteChannel { channel_id },
            "Suppression du canal",
        ),
        Pending::Kick(user_id) => (ClientMessage::Kick { user_id }, "Expulsion"),
    };
    Some(request)
}

fn ban(panel: &mut AdminPanel) -> Option<Request> {
    let draft = panel.ban.as_mut()?;
    match ban_duration(draft.choice, draft.custom.text()) {
        Ok(duration) => {
            let user_id = draft.user;
            panel.ban = None;
            Some((ClientMessage::Ban { user_id, duration }, "Bannissement"))
        }
        Err(error) => {
            draft.error = Some(error);
            None
        }
    }
}

fn rename_server(panel: &mut AdminPanel) -> Option<Request> {
    match ServerName::new(panel.server_name.text().trim()) {
        Ok(name) => {
            panel.server_name.accept();
            Some((
                ClientMessage::SetServerName { name },
                "Renommage du serveur",
            ))
        }
        Err(_) => {
            panel.error = Some("Le nom du serveur fait de 1 à 64 caractères".to_owned());
            None
        }
    }
}

fn set_password(panel: &mut AdminPanel, revisions: &mut Revisions) -> Option<Request> {
    match ServerPassword::new(panel.server_password.text()) {
        Ok(password) => {
            panel.server_password.write("", revisions);
            let message = ClientMessage::SetServerPassword {
                password: Some(password),
            };
            Some((message, "Changement du mot de passe"))
        }
        Err(_) => {
            panel.error =
                Some("Le mot de passe fait de 1 à 128 caractères, sur une ligne".to_owned());
            None
        }
    }
}
