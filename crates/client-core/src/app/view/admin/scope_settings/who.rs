//! « Qui peut ? » (F604): for each action, the roles that may do it.

use disvoice_protocol::{
    ActionSetting, ChannelAction, ChannelType, RightState, RoleId, RoleIds, RoleInfo,
    ScopeSettings, SettingKey, SettingState, SettingValue,
};

use super::super::parts::{CheckListView, CheckRowView, CheckState, check_list};
use super::{OriginView, Page, act, is_own};
use crate::app::intent::{AdminChannelIntent, SelectId};
use crate::i18n::{AdminLabel, AgreementLabel, ScopeLabel, ScopeText, SeeAsLabel};
use crate::state::roles::{Nature, nature};

/// The lists of roles of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WhoView {
    /// Those of every channel.
    pub everywhere: Vec<AllowedView>,
    /// Title of those of the voice channels.
    pub voice_title: String,
    /// Those of the voice channels; empty for a text channel.
    pub voice: Vec<AllowedView>,
    /// An admin needs none of them.
    pub note: String,
}

/// The roles that may do something.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllowedView {
    /// Name of the action, « Membre +2 », and the roles once unfolded.
    pub list: CheckListView,
    /// Where it comes from.
    pub origin: OriginView,
    /// The channels that do not follow it.
    pub except: Option<String>,
}

/// How many lists are its own.
pub(super) fn own(settings: &ScopeSettings) -> usize {
    let lists = settings.allowed.as_slice().iter();
    lists.filter(|list| is_own(&list.roles)).count()
}

impl Page<'_> {
    pub(super) fn who(&self, settings: &ScopeSettings) -> WhoView {
        let lists = settings.allowed.as_slice().iter();
        let (everywhere, voice): (Vec<_>, Vec<_>) =
            lists.partition(|list| list.action.exists_in(ChannelType::Text));
        let views = |lists: Vec<&ActionSetting>| {
            let views = lists.into_iter().map(|list| self.allowed(list));
            views.collect()
        };
        WhoView {
            everywhere: views(everywhere),
            voice_title: AdminLabel::VoiceGroup.text(self.lang).to_owned(),
            voice: views(voice),
            note: self.label(ScopeLabel::AdminsAlways),
        }
    }

    fn allowed(&self, setting: &ActionSetting) -> AllowedView {
        let (action, state) = (setting.action, &setting.roles.state);
        let title = SeeAsLabel::Action(action).text(self.lang).to_owned();
        let value = self.in_short(state.value());
        let id = SelectId::new(format!("allowed-{action:?}"));
        AllowedView {
            list: check_list(self.panel, id, (title, value), || self.rows(action, state)),
            origin: self.origin(SettingKey::Allowed { action }, state),
            except: self.except(setting.roles.exceptions),
        }
    }

    /// « Membre +2 »: the roles ticked, and how many others that gives it to.
    fn in_short(&self, listed: &RoleIds) -> String {
        let (roles, listed) = (self.state.roles(), listed.as_slice());
        let ticked = roles.all().iter().filter(|role| {
            listed.contains(&role.id) && roles.listed_above(role.id, listed).is_none()
        });
        let names: Vec<String> = ticked
            .map(|role| match (nature(role), roles.count_below(role.id)) {
                // Nobody is left out: a number would say nothing.
                (Nature::Everyone, _) | (_, 0) => role.name.to_string(),
                (Nature::Admin | Nature::Visitor | Nature::Created, others) => {
                    ScopeText::RoleAnd(role.name.to_string(), others).text(self.lang)
                }
            })
            .collect();
        match names.is_empty() {
            true => AgreementLabel::AdminsAlone.text(self.lang).to_owned(),
            false => names.join(", "),
        }
    }

    /// What is above first, then the roles that can be ticked.
    fn rows(&self, action: ChannelAction, state: &SettingState<RoleIds>) -> Vec<CheckRowView> {
        let followed = self.followed(state, |roles| self.in_short(roles));
        let first = followed.map(|label| CheckRowView {
            label,
            color: None,
            state: self.follows(action, state),
        });
        let roles = self.state.roles().all().iter();
        let offered =
            roles.filter(|role| matches!(nature(role), Nature::Created | Nature::Everyone));
        let listed = state.value().as_slice();
        let roles = offered.map(|role| self.role_row(action, role, listed));
        first.into_iter().chain(roles).collect()
    }

    /// The box of what is above: unticked, the same roles become its own.
    fn follows(&self, action: ChannelAction, state: &SettingState<RoleIds>) -> CheckState {
        match state {
            SettingState::Followed(above) => {
                let roles = above.value.clone();
                let value = SettingValue::Allowed { action, roles };
                CheckState::On(act(AdminChannelIntent::Set(self.scope, value)))
            }
            SettingState::Own { .. } => {
                let key = SettingKey::Allowed { action };
                CheckState::Off(act(AdminChannelIntent::Reset(self.scope, key)))
            }
        }
    }

    fn role_row(&self, action: ChannelAction, role: &RoleInfo, listed: &[RoleId]) -> CheckRowView {
        let set = |ticked| {
            act(AdminChannelIntent::SetRole(
                self.scope, action, role.id, ticked,
            ))
        };
        let state = match self.state.roles().listed_above(role.id, listed) {
            Some(above) => {
                CheckState::Held(ScopeText::AlsoRightsOf(above.name.to_string()).text(self.lang))
            }
            None if listed.contains(&role.id) => CheckState::On(set(RightState::NotGiven)),
            None => CheckState::Off(set(RightState::Given)),
        };
        CheckRowView {
            label: role.name.to_string(),
            color: Some(role.color.into()),
            state,
        }
    }
}
