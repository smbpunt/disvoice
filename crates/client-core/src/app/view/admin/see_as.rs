//! « Voir comme » on screen (F610): the two choices, then each action, yes or
//! no and why, in the words of what the server answered.

use disvoice_protocol::{
    AccessAnswer, AccessGrant, AccessLack, AccessSubject, CategoryId, ChannelId, ExplainedAction,
    RoleId, SettingsScope,
};

use super::super::super::intent::{AdminIntent, AdminSeeAsIntent, Intent, SelectId};
use super::super::super::model::AppModel;
use super::super::super::model::admin::see_as::channels_in_order;
use super::super::super::panels::admin::{AdminPanel, SeeAs};
use super::super::{ActionView, SelectView};
use crate::i18n::{
    AgreementLabel, ConnectionText, Lang, SeeAsLabel, SeeAsPlace, SeeAsReason, SeeAsText,
};
use crate::state::ServerState;
use crate::state::rights::ServerRight;

/// The « Voir comme » page, in place of the list of its tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeeAsView {
    /// Title.
    pub title: String,
    /// It changes nothing and warns nobody.
    pub hint: String,
    /// Back to the list.
    pub back: ActionView,
    /// Channel.
    pub channel: SelectView,
    /// Role or member.
    pub subject: SelectView,
    /// The actions that exist there, in the order of the settings.
    pub actions: Vec<SeenActionView>,
    /// In place of the actions: they are being read, or could not be.
    pub note: Option<String>,
}

/// An action, for the role or the member chosen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeenActionView {
    /// Its name.
    pub name: String,
    /// May they?
    pub allowed: bool,
    /// « Oui » or « Non ».
    pub answer: String,
    /// Why.
    pub reason: String,
}

fn send(action: AdminSeeAsIntent) -> Intent {
    Intent::Admin(AdminIntent::SeeAs(action))
}

/// The eye of a row: for the admins, once there is a channel to see.
pub(super) fn eye(state: &ServerState, action: AdminSeeAsIntent, lang: Lang) -> Option<ActionView> {
    let shown = state.may(ServerRight::Administer) && !state.channels().is_empty();
    shown.then(|| ActionView {
        label: SeeAsLabel::Title.text(lang).to_owned(),
        intent: send(action),
    })
}

/// The page, if it is open.
pub(super) fn view(model: &AppModel, panel: &AdminPanel, state: &ServerState) -> Option<SeeAsView> {
    let page = Page {
        model,
        open: panel.see_as.as_ref()?,
        state,
        lang: model.lang(),
    };
    let (actions, note) = match page.open.answer() {
        None => (Vec::new(), Some(page.label(SeeAsLabel::Reading))),
        Some(Ok(actions)) => {
            let actions = actions.as_slice().iter();
            (actions.map(|action| page.action(action)).collect(), None)
        }
        Some(Err(error)) => {
            let reason = ConnectionText::Request(error.clone(), model.zone).text(page.lang);
            let note = SeeAsText::Failed(reason).text(page.lang);
            (Vec::new(), Some(note))
        }
    };
    Some(SeeAsView {
        title: page.label(SeeAsLabel::Title),
        hint: page.label(SeeAsLabel::Hint),
        back: ActionView {
            label: page.label(SeeAsLabel::Back),
            intent: send(AdminSeeAsIntent::Close),
        },
        channel: page.channel(),
        subject: page.subject(),
        actions,
        note,
    })
}

/// What the page is made from.
struct Page<'a> {
    model: &'a AppModel,
    open: &'a SeeAs,
    state: &'a ServerState,
    lang: Lang,
}

impl Page<'_> {
    fn label(&self, label: SeeAsLabel) -> String {
        label.text(self.lang).to_owned()
    }

    fn channel(&self) -> SelectView {
        self.model.select(
            SelectId::new("see-as-channel"),
            SeeAsLabel::Channel.text(self.lang),
            &self.open.channel(),
            channels_in_order(self.state).map(|channel| channel.id),
            |id| self.channel_name(*id),
            |id| send(AdminSeeAsIntent::Channel(id)),
        )
    }

    fn channel_name(&self, id: ChannelId) -> String {
        let channel = self.state.channel(id);
        channel.map_or_else(
            || AgreementLabel::SomeChannel.text(self.lang).to_owned(),
            |channel| channel.name.to_string(),
        )
    }

    /// The roles, those connected, then the one chosen by the eye of their row
    /// if they are not.
    fn subject(&self) -> SelectView {
        let roles = self.state.roles().all().iter();
        let roles = roles.map(|role| AccessSubject::Role { role_id: role.id });
        let online = self.state.column().into_iter().map(|user| user.user_id);
        let chosen = self.open.member().map(|(user, _)| user);
        let away = chosen.filter(|user| self.state.online_user(*user).is_none());
        let members = online.chain(away);
        let members = members.map(|user_id| AccessSubject::Member { user_id });
        self.model.select(
            SelectId::new("see-as-subject"),
            SeeAsLabel::Subject.text(self.lang),
            &self.open.subject(),
            roles.chain(members),
            |subject| self.subject_name(*subject),
            |subject| send(AdminSeeAsIntent::Subject(subject)),
        )
    }

    fn subject_name(&self, subject: AccessSubject) -> String {
        match subject {
            AccessSubject::Role { role_id } => {
                SeeAsText::Role(self.role_name(role_id)).text(self.lang)
            }
            AccessSubject::Member { user_id } => {
                let online = self.state.online_user(user_id);
                let chosen = self.open.member().filter(|(user, _)| *user == user_id);
                let online = online.map(|user| user.nickname.as_str());
                let name = online.or(chosen.map(|(_, name)| name));
                name.map_or_else(|| self.label(SeeAsLabel::SomeMember), str::to_owned)
            }
        }
    }

    fn role_name(&self, id: RoleId) -> String {
        let role = self.state.roles().get(id);
        role.map_or_else(
            || AgreementLabel::SomeRole.text(self.lang).to_owned(),
            |role| role.name.to_string(),
        )
    }

    fn action(&self, explained: &ExplainedAction) -> SeenActionView {
        let (allowed, reason) = match &explained.answer {
            AccessAnswer::Yes(grant) => (true, self.grant(grant)),
            AccessAnswer::No(lack) => (false, self.lack(lack)),
        };
        let answer = if allowed {
            SeeAsLabel::Yes
        } else {
            SeeAsLabel::No
        };
        SeenActionView {
            name: self.label(SeeAsLabel::Action(explained.action)),
            allowed,
            answer: self.label(answer),
            reason: reason.text(self.lang),
        }
    }

    fn grant(&self, grant: &AccessGrant) -> SeeAsReason {
        match grant {
            AccessGrant::Admin => SeeAsReason::Admin,
            AccessGrant::Role { role_id, from } => {
                SeeAsReason::Thanks(self.role_name(*role_id), self.place(*from))
            }
            AccessGrant::Moved => SeeAsReason::Moved,
            AccessGrant::Unknown => SeeAsReason::Unknown,
        }
    }

    fn lack(&self, lack: &AccessLack) -> SeeAsReason {
        let named = |roles: &[RoleId]| roles.iter().map(|id| self.role_name(*id)).collect();
        match lack {
            AccessLack::Roles { roles, from } => {
                SeeAsReason::Needs(named(roles.as_slice()), self.place(*from))
            }
            AccessLack::Hidden { roles, from } => {
                SeeAsReason::Unseen(named(roles.as_slice()), self.place(*from))
            }
            AccessLack::SwitchedOff => SeeAsReason::SwitchedOff,
            AccessLack::Unknown => SeeAsReason::Unknown,
        }
    }

    fn place(&self, from: SettingsScope) -> SeeAsPlace {
        match from {
            SettingsScope::Server => SeeAsPlace::Server,
            SettingsScope::Category { category_id } => {
                SeeAsPlace::Category(self.category(category_id))
            }
            SettingsScope::Channel { .. } => SeeAsPlace::Channel,
        }
    }

    fn category(&self, id: CategoryId) -> Option<String> {
        let mut categories = self.state.categories().iter();
        let category = categories.find(|category| category.id == id);
        category.map(|category| category.name.to_string())
    }
}
