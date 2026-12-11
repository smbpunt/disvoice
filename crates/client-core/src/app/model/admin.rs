//! Administration menu (F13, F26, F40–F41, F57, F73, F119, F236): visible to admins only
//! (decided here from the role), it translates the forms into requests.
//! The server remains the only judge: its refusals are displayed in the menu.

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
use super::{AppModel, transfers::channel_files};
use crate::i18n::{AdminAction, AdminLabel, AdminText, ConnectionText, Translated};
use crate::servers::RequestError;
use crate::state::ServerState;

/// Administration request and its name, to explain a refusal.
type Request = (ClientMessage, AdminAction);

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
            panel.error = Some(Translated::new(|lang| {
                AdminLabel::NotConnected.text(lang).to_owned()
            }));
            return Vec::new();
        };
        panel.error = None;
        let server = panel.server;
        if let AdminIntent::SetChannelFiles(channel, files) = action {
            return vec![channel_files::request(server, channel, files)];
        }
        let form = Form {
            panel,
            revisions: &mut self.revisions,
        };
        apply(form, action, state)
            .map(|(message, action)| Command::Request {
                server,
                message,
                purpose: Purpose::Admin(action),
            })
            .into_iter()
            .collect()
    }

    /// Opens the menu of the displayed server, for an admin only (F40).
    fn open_admin(&mut self, states: &dyn ServerStates) {
        let Some(server) = self.selected() else {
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

    /// Server refusal (`forbidden`, `invalid_state`, `not_found`...).
    pub(super) fn admin_failed(&mut self, action: AdminAction, error: &RequestError) {
        let zone = self.zone;
        let text = Translated::new(|lang| {
            let reason = ConnectionText::Request(error.clone(), zone).text(lang);
            AdminText::Failed { action, reason }.text(lang)
        });
        match self.panel.as_mut() {
            Some(Panel::Admin(panel)) => panel.error = Some(text),
            Some(_) | None => self.notice = Some(text),
        }
    }
}

/// The open menu and what is needed to rewrite its fields.
struct Form<'a> {
    panel: &'a mut AdminPanel,
    revisions: &'a mut Revisions,
}

impl Form<'_> {
    /// Input refused: the rule to follow, displayed in the menu.
    fn refuse(&mut self, rule: AdminLabel) {
        self.panel.error = Some(Translated::new(|lang| rule.text(lang).to_owned()));
    }
}

fn apply(form: Form<'_>, action: AdminIntent, state: &ServerState) -> Option<Request> {
    match action {
        AdminIntent::Open
        | AdminIntent::ShowTab(_)
        | AdminIntent::SetNewChannelKind(_)
        | AdminIntent::SetNewChannelCategory(_)
        | AdminIntent::StartRename(_)
        | AdminIntent::Delete(_)
        | AdminIntent::Kick(_)
        | AdminIntent::StartBan(_)
        | AdminIntent::SelectBan(_)
        | AdminIntent::SetChannelFiles(..) => {
            prepare(form.panel, action, state, form.revisions);
            None
        }
        AdminIntent::CreateCategory => create_category(form),
        AdminIntent::CreateChannel => create_channel(form, state),
        AdminIntent::ConfirmRename => rename(form),
        AdminIntent::Move(target, step) => move_target(state, target, step),
        AdminIntent::MoveToNextCategory(channel) => move_to_next_category(state, channel),
        AdminIntent::Confirm => confirm(form.panel),
        AdminIntent::StepBitrate(channel_id, step) => {
            let bitrate = step_bitrate(state.channel_bitrate(channel_id)?, step)?;
            let message = ClientMessage::SetChannelBitrate {
                channel_id,
                bitrate,
            };
            Some((message, AdminAction::Bitrate))
        }
        AdminIntent::SetChannelHistory(channel_id, history) => Some((
            ClientMessage::SetChannelHistory {
                channel_id,
                history,
            },
            AdminAction::History,
        )),
        AdminIntent::SetChannelAudience(channel_id, audience) => Some((
            ClientMessage::SetChannelAudience {
                channel_id,
                audience,
            },
            AdminAction::Audience,
        )),
        AdminIntent::SetChannelShare(channel_id, share) => Some((
            ClientMessage::SetChannelShare { channel_id, share },
            AdminAction::SharePolicy,
        )),
        AdminIntent::SetChannelFormatting(channel_id, formatting) => Some((
            ClientMessage::SetChannelFormatting {
                channel_id,
                formatting,
            },
            AdminAction::Formatting,
        )),
        AdminIntent::ConfirmBan => ban(form),
        AdminIntent::SetRole(user_id, role) => Some((
            ClientMessage::SetRole { user_id, role },
            AdminAction::SetRole,
        )),
        AdminIntent::RenameServer => rename_server(form),
        AdminIntent::SetPassword => set_password(form),
        AdminIntent::MakePublic => {
            let message = ClientMessage::SetServerPassword { password: None };
            Some((message, AdminAction::RemovePassword))
        }
    }
}

/// Actions that prepare the form without sending anything.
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
        | AdminIntent::SetChannelFormatting(..)
        | AdminIntent::SetChannelFiles(..)
        | AdminIntent::ConfirmBan
        | AdminIntent::SetRole(..)
        | AdminIntent::RenameServer
        | AdminIntent::SetPassword
        | AdminIntent::MakePublic => {}
    }
}

fn create_category(mut form: Form<'_>) -> Option<Request> {
    let Ok(name) = CategoryName::new(form.panel.new_category.text().trim()) else {
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    form.panel.new_category.write("", form.revisions);
    Some((
        ClientMessage::CreateCategory { name },
        AdminAction::CreateCategory,
    ))
}

fn create_channel(mut form: Form<'_>, state: &ServerState) -> Option<Request> {
    let Ok(name) = ChannelName::new(form.panel.new_channel.text().trim()) else {
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    let panel = form.panel;
    let category_id = panel
        .new_parent
        .filter(|id| state.categories().iter().any(|category| category.id == *id));
    let channel_type = match panel.new_kind {
        ChannelKindView::Text => ChannelType::Text,
        ChannelKindView::Voice => ChannelType::Voice,
    };
    panel.new_channel.write("", form.revisions);
    let message = ClientMessage::CreateChannel {
        category_id,
        name,
        channel_type,
    };
    Some((message, AdminAction::CreateChannel))
}

fn rename(mut form: Form<'_>) -> Option<Request> {
    let (target, text) = form.panel.rename.as_ref()?;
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
        form.refuse(AdminLabel::NameRule);
        return None;
    };
    form.panel.rename = None;
    Some((message, AdminAction::Rename))
}

/// Current name of a category or a channel; `None` if it no longer exists.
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

/// Moves up or down among the neighbours: categories among themselves, a
/// channel among those of its category.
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
            Some((message, AdminAction::MoveCategory))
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
            Some((message, AdminAction::MoveChannel))
        }
    }
}

/// Moves a channel to the end of the next category.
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
    Some((message, AdminAction::MoveChannel))
}

fn confirm(panel: &mut AdminPanel) -> Option<Request> {
    let request = match panel.pending.take()? {
        Pending::Delete(AdminTarget::Category(category_id)) => (
            ClientMessage::DeleteCategory { category_id },
            AdminAction::DeleteCategory,
        ),
        Pending::Delete(AdminTarget::Channel(channel_id)) => (
            ClientMessage::DeleteChannel { channel_id },
            AdminAction::DeleteChannel,
        ),
        Pending::Kick(user_id) => (ClientMessage::Kick { user_id }, AdminAction::Kick),
    };
    Some(request)
}

fn ban(form: Form<'_>) -> Option<Request> {
    let draft = form.panel.ban.as_mut()?;
    match ban_duration(draft.choice, draft.custom.text()) {
        Ok(duration) => {
            let user_id = draft.user;
            form.panel.ban = None;
            Some((ClientMessage::Ban { user_id, duration }, AdminAction::Ban))
        }
        Err(error) => {
            draft.error = Some(Translated::new(|lang| error.text(lang).to_owned()));
            None
        }
    }
}

fn rename_server(mut form: Form<'_>) -> Option<Request> {
    match ServerName::new(form.panel.server_name.text().trim()) {
        Ok(name) => {
            form.panel.server_name.accept();
            Some((
                ClientMessage::SetServerName { name },
                AdminAction::RenameServer,
            ))
        }
        Err(_) => {
            form.refuse(AdminLabel::ServerNameRule);
            None
        }
    }
}

fn set_password(mut form: Form<'_>) -> Option<Request> {
    match ServerPassword::new(form.panel.server_password.text()) {
        Ok(password) => {
            form.panel.server_password.write("", form.revisions);
            let message = ClientMessage::SetServerPassword {
                password: Some(password),
            };
            Some((message, AdminAction::SetPassword))
        }
        Err(_) => {
            form.refuse(AdminLabel::PasswordRule);
            None
        }
    }
}
