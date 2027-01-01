//! Synchronized server on screen: header and rooms (F180), centre as
//! chat or call view (F181, F184), online members (F183), and my
//! nickname at the bottom of the rooms.

use disvoice_protocol::{ChannelId, MemberCount};

use super::super::model::admin::page;
use super::super::model::{AppModel, Slot};
use super::super::monogram::Monogram;
use super::super::panels::{MenuAccess, server_menu};
use super::super::states::ServerStates;
use super::{
    CenterView, InCall, MembersView, ServerView, StorageAlertView, call, channels, chat, direct,
    presence, side, storage, voice, webcam_seats,
};
use crate::i18n::{ConnectionText, Lang, WelcomeText};
use crate::servers::ConnectionStatus;
use crate::state::rights::ServerRight;
use crate::state::{PlaceInfo, ServerState};

impl AppModel {
    pub(super) fn server_view(
        &self,
        slot: &Slot,
        state: &ServerState,
        states: &dyn ServerStates,
        invite: Option<String>,
        in_call: &InCall<'_>,
    ) -> ServerView {
        let lang = self.lang();
        let active_voice = states
            .active_voice()
            .filter(|(server, _)| *server == slot.id)
            .map(|(_, channel)| channel);
        let me = state.online_user(state.user_id()).map_or_else(
            || slot.saved.nickname.to_string(),
            |user| user.nickname.to_string(),
        );
        let name = state.name().to_string();
        ServerView {
            id: slot.id,
            monogram: Monogram::of(&name),
            photo: self.server_photo_key(slot, Some(state)),
            name,
            online: online(state, lang),
            banner: self.reconnecting_banner(slot),
            groups: channels::groups(self, slot, state, active_voice),
            direct: direct::section(self, slot, state),
            center: self.center(slot, state, states, active_voice, in_call),
            members: self.members(slot, state, states),
            side: side::view(self, slot, state, states),
            me_monogram: Monogram::of(&me),
            me_photo: self.photo_key(state, (slot.id, state.user_id()), None),
            me,
            my_voice: active_voice.and_then(|channel| call::in_voice(state, channel, lang)),
            // Microphone and headset are here when there is no voice: otherwise
            // the call bar carries them, whichever server is displayed.
            mute_in_panel: voice::bar(self, states).is_none(),
            admin: state.may(ServerRight::Administer),
            role: state
                .shown_role(state.user_id())
                .map_or_else(String::new, |role| role.name.to_string()),
            status_menu: presence::menu(self, lang),
            menu: (self.server_menu == Some(slot.id)).then(|| {
                let admin = match state.may(ServerRight::Administer) {
                    true => MenuAccess::Admin,
                    false if page::tabs(state).next().is_some() => MenuAccess::SomeTabs,
                    false => MenuAccess::NoTab,
                };
                server_menu(admin, invite.is_some(), state.features().server_photo)
            }),
            level_menu: super::notifications::menu(self, state),
            invite,
            storage_alert: self.storage_alert(slot, state, lang),
        }
    }

    /// Right column of members: the participants of a displayed
    /// conversation (F323), otherwise the online members (F183).
    fn members(&self, slot: &Slot, state: &ServerState, states: &dyn ServerStates) -> MembersView {
        let me = self.status_now(states);
        match slot.channel.and_then(|channel| state.place(channel)) {
            Some(PlaceInfo::Conversation(conversation)) => {
                direct::participants(self, state, (slot, conversation), me)
            }
            Some(PlaceInfo::Channel(_)) | None => call::members(self, state, slot.id, me),
        }
    }

    /// "Reconnecting" banner of a server whose connection is retried.
    fn reconnecting_banner(&self, slot: &Slot) -> Option<String> {
        match &slot.status {
            ConnectionStatus::Reconnecting { .. } => {
                Some(ConnectionText::Status(slot.status.clone(), self.zone).text(self.lang()))
            }
            ConnectionStatus::Connecting
            | ConnectionStatus::Connected
            | ConnectionStatus::Stopped(_) => None,
        }
    }

    /// Storage alert banner, unless closed on this client (F260, F267).
    fn storage_alert(
        &self,
        slot: &Slot,
        state: &ServerState,
        lang: Lang,
    ) -> Option<StorageAlertView> {
        let closed = self
            .interface
            .storage_alerts
            .get(&slot.saved.address.to_string())
            .copied();
        storage::alert(state, closed, self.storage.clock.date(), lang)
    }

    /// Centre: the call view when the displayed room is the voice room one
    /// is in (F181), with the videos watched in it (F185), otherwise the
    /// chat of the displayed channel (F184).
    fn center(
        &self,
        slot: &Slot,
        state: &ServerState,
        states: &dyn ServerStates,
        active_voice: Option<ChannelId>,
        in_call: &InCall<'_>,
    ) -> CenterView {
        if let Some(channel) = active_voice.filter(|_| self.call_shown(states)) {
            let place = (slot.id, channel);
            let mosaic = in_call.mosaic.as_ref();
            let mosaic = mosaic.filter(|(at, _)| *at == place);
            let mosaic = mosaic.map(|(_, mosaic)| mosaic.clone());
            let webcams = webcam_seats::view(self, (state, states), place, in_call.webcams);
            let videos = (mosaic, webcams);
            return CenterView::Call(Box::new(call::view(self, (state, states), place, videos)));
        }
        chat::view(self, slot, state, states.active_voice()).map_or(CenterView::NoChannel, |chat| {
            CenterView::Chat(Box::new(chat))
        })
    }
}

/// « {n} en ligne · {m} membres » (F169, F314): the online members I see,
/// an Invisible one not among them (F286), then every member if the server
/// tells me how many there are (F602).
pub(super) fn online(state: &ServerState, lang: Lang) -> String {
    WelcomeText::Online {
        online: state.users().len(),
        members: state.member_count().map(MemberCount::get),
    }
    .text(lang)
}
