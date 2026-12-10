//! Serveur synchronisé à l'écran : en-tête et salons (F180), centre en
//! chat ou en vue d'appel (F181, F184), membres en ligne (F183), et mon
//! pseudo en bas des salons.

use disvoice_protocol::{ChannelId, Role};

use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::super::panels::server_menu;
use super::super::states::ServerStates;
use super::{CenterView, ServerView, call, channels, chat, share, side, voice};
use crate::i18n::{ConnectionText, ServersLabel, WelcomeText};
use crate::servers::ConnectionStatus;
use crate::state::ServerState;

impl AppModel {
    pub(super) fn server_view(
        &self,
        slot: &Slot,
        state: &ServerState,
        states: &dyn ServerStates,
        invite: Option<String>,
        in_call: Option<&share::InCall>,
    ) -> ServerView {
        let lang = self.lang();
        let active_voice = states
            .active_voice()
            .filter(|(server, _)| *server == slot.id)
            .map(|(_, channel)| channel);
        let banner = match &slot.status {
            ConnectionStatus::Reconnecting { .. } => {
                Some(ConnectionText::Status(slot.status.clone(), self.zone).text(lang))
            }
            ConnectionStatus::Connecting
            | ConnectionStatus::Connected
            | ConnectionStatus::Stopped(_) => None,
        };
        let me = state
            .users()
            .iter()
            .find(|user| user.user_id == state.user_id())
            .map_or_else(
                || slot.saved.nickname.to_string(),
                |user| user.nickname.to_string(),
            );
        let name = state.name().to_string();
        ServerView {
            id: slot.id,
            monogram: Monogram::of(&name),
            name,
            online: WelcomeText::Online(state.users().len()).text(lang),
            banner,
            groups: channels::groups(self, slot, state, active_voice),
            center: self.center(slot, state, states, active_voice, in_call),
            members: call::members(state, lang),
            side: side::view(self, slot, state),
            me_monogram: Monogram::of(&me),
            me,
            my_voice: active_voice.and_then(|channel| call::in_voice(state, channel, lang)),
            // Micro et casque sont ici quand il n'y a pas de vocal : sinon
            // la barre d'appel les porte, quel que soit le serveur affiché.
            mute_in_panel: voice::bar(self, states).is_none(),
            admin: state.role() == Role::Admin,
            role: ServersLabel::Role(state.role()).text(lang).to_owned(),
            menu: (self.server_menu == Some(slot.id))
                .then(|| server_menu(state.role(), invite.is_some())),
            invite,
        }
    }

    /// Centre : la vue d'appel quand le salon affiché est le vocal où
    /// l'on est (F181), avec le partage qui y est regardé (F185), sinon le
    /// chat du canal affiché (F184).
    fn center(
        &self,
        slot: &Slot,
        state: &ServerState,
        states: &dyn ServerStates,
        active_voice: Option<ChannelId>,
        in_call: Option<&share::InCall>,
    ) -> CenterView {
        if let Some(channel) = active_voice.filter(|_| self.call_shown(states)) {
            let shared = in_call
                .filter(|(place, _)| *place == (slot.id, channel))
                .map(|(_, shared)| shared.clone());
            return CenterView::Call(Box::new(call::view(state, channel, shared, self.lang())));
        }
        chat::view(self, slot, state, states.active_voice()).map_or(CenterView::NoChannel, |chat| {
            CenterView::Chat(Box::new(chat))
        })
    }
}
