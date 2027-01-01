//! Settings of the server, of a category or of a channel in the administration
//! menu (F583, F611, F612), in two parts: « Qui peut ? » ([`who`]), and the
//! other settings ([`others`]). Values, where they come from and exceptions are
//! what the server last told.

use disvoice_protocol::{
    CategoryId, ChannelKind, Followed, ScopeSettings, Setting, SettingExceptions, SettingKey,
    SettingState, SettingsScope,
};

use super::super::super::intent::{AdminChannelIntent, AdminIntent, Intent, SettingsPane};
use super::super::super::model::AppModel;
use super::super::super::panels::admin::{AdminPanel, ScopePanel};
use super::super::ActionView;
use super::channels::category_name;
use crate::i18n::{Above, AdminLabel, AgreementLabel, ConnectionText, Lang, ScopeLabel, ScopeText};
use crate::state::ServerState;

#[cfg(test)]
pub(crate) mod flat;
mod others;
mod who;

pub use others::{FollowedSelectView, OtherSettingsView};
pub use who::{AllowedView, WhoView};

/// The settings of a place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeSettingsView {
    /// What they are for.
    pub scope: SettingsScope,
    /// Its name.
    pub name: String,
    /// « Canal vocal · Jeux ».
    pub place: String,
    /// The settings; otherwise why there are none: they are being read, or
    /// could not be.
    pub content: Result<ScopeContentView, String>,
}

/// The settings, once read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopeContentView {
    /// « Tout reprendre de la catégorie », once there is something to give
    /// back.
    pub reset: Option<ActionView>,
    /// The two parts.
    pub panes: [PaneTabView; 2],
    /// The one that is shown.
    pub pane: PaneView,
}

/// Button of a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneTabView {
    /// Which part.
    pub pane: SettingsPane,
    /// Its name.
    pub label: String,
    /// How many values of its own are in it; `None`: no value, or the server,
    /// whose values are all its own.
    pub own: Option<usize>,
    /// It is the one shown.
    pub shown: bool,
}

impl PaneTabView {
    /// Shows this part.
    pub fn show(&self) -> Intent {
        act(AdminChannelIntent::ShowPane(self.pane))
    }
}

/// The part shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaneView {
    /// « Qui peut ? ».
    Who(WhoView),
    /// The other settings.
    Others(Box<OtherSettingsView>),
}

/// Where the value of a setting comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginView {
    /// From above, named: the value is greyed.
    Above(String),
    /// Its own: gives back to what is above. `None`: nothing is above the
    /// server.
    Own(Option<ActionView>),
}

fn act(action: AdminChannelIntent) -> Intent {
    Intent::Admin(AdminIntent::Channels(action))
}

/// What the settings of a place are made from.
struct Page<'a> {
    model: &'a AppModel,
    panel: &'a AdminPanel,
    state: &'a ServerState,
    scope: SettingsScope,
    /// What is right above the place; nothing above the server.
    above: Option<Above>,
    lang: Lang,
}

/// The settings open, while their place is there.
pub(super) fn view(
    model: &AppModel,
    panel: &AdminPanel,
    state: &ServerState,
) -> Option<ScopeSettingsView> {
    let open = panel.channels.settings.as_ref()?;
    let (scope, lang) = (open.scope(), model.lang());
    let (name, place, above) = heading(scope, state, lang)?;
    let page = Page {
        model,
        panel,
        state,
        scope,
        above,
        lang,
    };
    Some(ScopeSettingsView {
        scope,
        name,
        place,
        content: page.content(open),
    })
}

/// Name, what is under it, and what is right above; `None` once it is gone.
fn heading(
    scope: SettingsScope,
    state: &ServerState,
    lang: Lang,
) -> Option<(String, String, Option<Above>)> {
    Some(match scope {
        SettingsScope::Server => (
            ScopeLabel::AllChannels.text(lang).to_owned(),
            ScopeLabel::Starting.text(lang).to_owned(),
            None,
        ),
        SettingsScope::Category { category_id } => (
            category(state, category_id)?,
            AdminLabel::CategoryTitle.text(lang).to_owned(),
            Some(Above::Server),
        ),
        SettingsScope::Channel { channel_id } => {
            let channel = state.channel(channel_id)?;
            let kind = match channel.kind {
                ChannelKind::Voice { .. } => AdminLabel::VoiceChannel,
                ChannelKind::Text => AdminLabel::TextChannel,
            };
            let category = category_name(state, channel.category_id, lang);
            let above = match channel.category_id {
                Some(_) => Above::Category,
                None => Above::Server,
            };
            (
                channel.name.to_string(),
                format!("{} · {category}", kind.text(lang)),
                Some(above),
            )
        }
    })
}

fn category(state: &ServerState, id: CategoryId) -> Option<String> {
    let mut categories = state.categories().iter();
    let found = categories.find(|category| category.id == id)?;
    Some(found.name.to_string())
}

fn is_own<T>(setting: &Setting<T>) -> bool {
    matches!(setting.state, SettingState::Own { .. })
}

impl Page<'_> {
    fn label(&self, label: ScopeLabel) -> String {
        label.text(self.lang).to_owned()
    }

    fn content(&self, open: &ScopePanel) -> Result<ScopeContentView, String> {
        let Some(settings) = open.settings() else {
            return Err(match open.failure() {
                None => self.label(ScopeLabel::Reading),
                Some(error) => {
                    let why = ConnectionText::Request(error.clone(), self.model.zone);
                    ScopeText::Failed(why.text(self.lang)).text(self.lang)
                }
            });
        };
        let own = [who::own(settings), others::own(settings)];
        let shown = self.panel.channels.pane;
        let tab = |pane, label, own: usize| PaneTabView {
            pane,
            label: self.label(label),
            own: Some(own).filter(|own| *own > 0 && self.above.is_some()),
            shown: pane == shown,
        };
        Ok(ScopeContentView {
            reset: self
                .above
                .filter(|_| own.iter().sum::<usize>() > 0)
                .map(|above| ActionView {
                    label: self.label(ScopeLabel::GiveAllBack(above)),
                    intent: act(AdminChannelIntent::ResetAll(self.scope)),
                }),
            panes: [
                tab(SettingsPane::Who, ScopeLabel::Who, own[0]),
                tab(SettingsPane::Others, ScopeLabel::Others, own[1]),
            ],
            pane: self.pane(shown, settings),
        })
    }

    fn pane(&self, shown: SettingsPane, settings: &ScopeSettings) -> PaneView {
        match shown {
            SettingsPane::Who => PaneView::Who(self.who(settings)),
            SettingsPane::Others => PaneView::Others(Box::new(self.others(settings))),
        }
    }

    /// Where a value comes from, and the arrow that gives it back.
    fn origin<T>(&self, key: SettingKey, state: &SettingState<T>) -> OriginView {
        match state {
            SettingState::Followed(Followed { from, .. }) => OriginView::Above(self.place(*from)),
            SettingState::Own { .. } => OriginView::Own(self.above.map(|above| ActionView {
                label: self.label(ScopeLabel::GiveBack(above)),
                intent: act(AdminChannelIntent::Reset(self.scope, key)),
            })),
        }
    }

    /// The place a value is set for.
    fn place(&self, from: SettingsScope) -> String {
        let name = match from {
            SettingsScope::Server => None,
            SettingsScope::Category { category_id } => category(self.state, category_id),
            SettingsScope::Channel { channel_id } => Some(self.channel(channel_id)),
        };
        name.unwrap_or_else(|| self.label(ScopeLabel::FromServer))
    }

    fn channel(&self, id: disvoice_protocol::ChannelId) -> String {
        self.state.channel(id).map_or_else(
            || AgreementLabel::SomeChannel.text(self.lang).to_owned(),
            |channel| channel.name.to_string(),
        )
    }

    /// The value it would follow, in the words of the first choice: « Comme
    /// la catégorie (Membre +2) ». `None` for the server.
    fn followed<T>(&self, state: &SettingState<T>, name: impl Fn(&T) -> String) -> Option<String> {
        let value = match state {
            SettingState::Own { above, .. } => &above.as_ref()?.value,
            SettingState::Followed(followed) => &followed.value,
        };
        Some(ScopeText::As(self.above?, name(value)).text(self.lang))
    }

    /// « Sauf Salon vocal ».
    fn except(&self, exceptions: SettingExceptions) -> Option<String> {
        let text = match exceptions {
            SettingExceptions::None => return None,
            SettingExceptions::One { channel_id } => ScopeText::Except(self.channel(channel_id)),
            SettingExceptions::Several { count } => ScopeText::ExceptSeveral(count),
        };
        Some(text.text(self.lang))
    }
}
