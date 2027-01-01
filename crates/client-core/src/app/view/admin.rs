//! Administration menu on screen (F13, F26, F40, F41, F57, F73, F119,
//! F199, F236, F469): what every tab shares, then each tab from its module.

use super::super::intent::AdminTab;
use super::super::model::admin::page;
use super::super::panels::admin::AdminPanel;
use super::super::states::ServerStates;
use super::admin_types::AdminView;
use super::{admin_theme, member_card, preview_settings, storage, voice};
use crate::i18n::AdminLabel;

mod channels;
#[cfg(feature = "test-support")]
mod interface_tests;
mod member_types;
mod members;
pub(crate) mod parts;
mod question;
mod roles;
mod scope_settings;
mod see_as;
mod server;

pub use channels::{
    AdminCategoryView, AdminChannelView, AdminChannelsView, AdminGroupView, AllChannelsView,
    GearView,
};
pub use member_types::{
    AdminMemberView, AdminMembersView, BanOption, BanView, BannedView, MemberFilterView,
    MemberGroupView, MemberSearchView,
};
pub use parts::{CheckListView, CheckRowView, CheckState, PillView};
pub use question::{AdminQuestionView, ChangedChannelView, ChangedChannelsView};
pub use roles::{AdminRoleView, AdminRolesView, RoleHoldersView, RoleRightsView, RoleSettingsView};
#[cfg(test)]
pub(crate) use scope_settings::flat::FlatSettings;
pub use scope_settings::{
    AllowedView, FollowedSelectView, OriginView, OtherSettingsView, PaneTabView, PaneView,
    ScopeContentView, ScopeSettingsView, WhoView,
};
pub use see_as::{SeeAsView, SeenActionView};
pub use server::AdminServerView;

pub(super) fn view(
    model: &super::super::model::AppModel,
    panel: &AdminPanel,
    states: &dyn ServerStates,
) -> Option<AdminView> {
    let (zone, lang) = (model.zone, model.lang());
    let state = states.state(panel.server)?;
    Some(AdminView {
        title: state.name().to_string(),
        waiting: model
            .admin_page_waits()
            .then(|| AdminLabel::Reconnecting.text(lang).to_owned()),
        voice: voice::beside(model, panel.server, states),
        card: panel
            .card
            .as_ref()
            .and_then(|card| member_card::view(model, card, states))
            .map(Box::new),
        question: question::view(panel, state, model.admin_page_waits(), lang),
        see_as: see_as::view(model, panel, state),
        tabs: page::tabs(state).collect(),
        tab: panel.tab,
        error: panel
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
        channels: channels::tab(model, panel, state),
        roles: roles::tab(model, panel, state),
        members: members::tab(model, panel, state),
        server: server::tab(model, panel, state),
        gifs: super::gifs::admin_gifs(model, panel, state, lang),
        storage: (panel.tab == AdminTab::Storage).then(|| storage::tab(panel, state, zone, lang)),
        removal: storage::cleanup_removal(panel, state, lang),
        link_previews: preview_settings::tab(model, panel, state),
        theme: (panel.tab == AdminTab::Theme)
            .then(|| admin_theme::view(model, panel.server, states))
            .flatten(),
    })
}
