//! Administration menu on screen (F13, F26, F40, F41, F57, F73, F119,
//! F199, F236, F469): what every tab shares, then each tab from its module.

use super::super::intent::{AdminTab, AdminTarget};
use super::super::panels::admin::{AdminPanel, Pending};
use super::super::states::ServerStates;
use super::admin_types::AdminView;
use super::{admin_theme, member_card, preview_settings, storage, voice};
use crate::i18n::{AdminLabel, AdminText};
use crate::state::ServerState;

mod channel;
mod channels;
mod members;
mod server;

pub(super) use channel::POLICIES;
pub use channels::{AdminCategoryView, AdminChannelView, AdminChannelsView, ParentOption};
pub use members::{AdminMemberView, AdminMembersView, BanOption, BanView, RoleChange};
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
        tab: panel.tab,
        error: panel
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
        confirm: panel
            .pending
            .map(|pending| confirm_text(pending, state).text(lang)),
        channels: channels::tab(model, &panel.channels, state),
        members: members::tab(panel, state, lang),
        server: server::tab(model, panel, state),
        gifs: super::gifs::admin_gifs(model, panel, state, lang),
        storage: (panel.tab == AdminTab::Storage).then(|| storage::tab(panel, state, zone, lang)),
        removal: storage::removal(panel, state, lang),
        retention: storage::retention_editor(panel, lang),
        link_previews: preview_settings::tab(panel, state, lang),
        theme: (panel.tab == AdminTab::Theme)
            .then(|| admin_theme::view(model, panel.server, states))
            .flatten(),
    })
}

fn confirm_text(pending: Pending, state: &ServerState) -> AdminText {
    match pending {
        Pending::Delete(AdminTarget::Category(id)) => {
            let name = state
                .categories()
                .iter()
                .find(|category| category.id == id)
                .map_or_else(String::new, |category| category.name.to_string());
            AdminText::ConfirmDeleteCategory(name)
        }
        Pending::Delete(AdminTarget::Channel(id)) => {
            let name = state
                .channels()
                .iter()
                .find(|channel| channel.id == id)
                .map_or_else(String::new, |channel| channel.name.to_string());
            AdminText::ConfirmDeleteChannel(name)
        }
        Pending::Kick(user) => AdminText::ConfirmKick(voice::nickname(state, user)),
    }
}
