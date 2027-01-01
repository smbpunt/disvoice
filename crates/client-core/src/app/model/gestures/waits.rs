//! What may wait for its second press (F569, F570): each target is there, on
//! screen, with nothing over it.

use super::super::super::arming::ArmTarget;
use super::super::super::intent::QueueOrder;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::super::chat::deletable;
use super::super::profile::link_shown;

impl AppModel {
    /// Is the target there, on screen, with nothing over it?
    pub(super) fn can_wait(&self, target: &ArmTarget, states: &dyn ServerStates) -> bool {
        match target {
            ArmTarget::Folder(folder) => {
                self.shelf.menu == Some(*folder)
                    && self.servers_page_in_front()
                    && self.shelf.library.folder(*folder).is_some()
            }
            ArmTarget::ProfileLink(server, link) => {
                self.nothing_over_the_panel() && link_shown(self.panel.as_ref(), *server, link)
            }
            ArmTarget::Message(server, channel, message) => {
                let chat = (*server, *channel);
                self.message_menu.is_open_on(chat, *message) && deletable(chat, *message, states)
            }
            ArmTarget::Preview(server, channel, message) => {
                self.message_menu.is_open_on((*server, *channel), *message)
                    && self.offers_preview_removal(*message, states)
            }
            ArmTarget::Participant(server, channel, user) => {
                self.participant_waits((*server, *channel, *user), states)
            }
            ArmTarget::MyPhoto(server, photo) => {
                self.nothing_over_the_panel()
                    && self.removable_photo(states) == Some((*server, photo))
            }
            ArmTarget::ServerPhoto(server, photo) => {
                self.launcher.is_none()
                    && self.removable_server_photo(states) == Some((*server, photo))
            }
            ArmTarget::ImportedTheme(theme) => {
                self.nothing_over_the_panel() && self.removable_theme(*theme)
            }
            ArmTarget::Queue(server, channel, media) => {
                self.queue_waits(((*server, *channel), *media), QueueOrder::Clear, states)
            }
            ArmTarget::Playback(server, channel, media) => {
                self.queue_waits(((*server, *channel), *media), QueueOrder::Stop, states)
            }
            ArmTarget::Card(member, loss) => {
                self.nothing_over_the_panel() && self.card_loses(*member, loss, states)
            }
            ArmTarget::Gif(server, gif) => self.gif_to_change(*server, gif).is_some(),
            ArmTarget::Kick(server, user) => self.member_to_kick(*server, *user, states),
            ArmTarget::Place(server, target) => self.may_change_place(*server, *target, states),
            ArmTarget::Role(server, role) => self.may_delete_role(*server, *role, states),
            ArmTarget::Password(server) => self.password_waits(*server, states),
            ArmTarget::Domain(server, list, domain) => {
                self.domain_waits(*server, (*list, domain), states)
            }
            ArmTarget::ServerTheme(server, theme) => self.theme_waits(*server, *theme, states),
        }
    }
}
