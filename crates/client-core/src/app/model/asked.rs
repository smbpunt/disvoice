//! Answers to the requests, handed to what sent them: those answered to
//! their sender alone ([`Command::Ask`]), and the `ack` or refusal of the
//! others ([`Command::Request`]).

use disvoice_protocol::ServerMessage;

use super::super::command::{Asked, Command, Purpose};
use super::super::states::ServerStates;
use super::AppModel;
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

impl AppModel {
    /// Answer (or refusal) of a request sent by [`Command::Ask`], already
    /// applied to the server's state when it carries conversations; a
    /// profile read may name a picture to show (F311).
    pub(crate) fn reply_arrived(
        &mut self,
        server: ServerId,
        (asked, result): (Asked, Result<ServerMessage, RequestError>),
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = match asked {
            Asked::Gifs(ticket) => self.gifs_answered(server, ticket, result),
            Asked::Storage(ask) => self.storage_reply(server, ask, result),
            Asked::Profile(ticket) => self.card_answered(server, ticket, result, states),
            Asked::MyProfile(ticket) => self.my_profile_arrived(server, ticket, result),
            Asked::Conversations => self.conversations_answered(server, result, states),
            Asked::OpenDirect | Asked::CreateGroup => self.direct_opened(server, result, states),
            Asked::FriendDirect(target, anchor) => {
                self.friend_direct_answered((target, anchor), result, states)
            }
            Asked::Members(ticket) => self.members_found(ticket, result),
            Asked::AdminMembers(ticket) => self.member_page_arrived(server, ticket, result, states),
            Asked::RoleHolders(ticket) => self.role_holders_arrived(server, ticket, result, states),
            Asked::Blocked(ticket) => self.blocked_arrived(server, ticket, result),
            Asked::ServerTheme(ticket) => self.server_theme_answered(server, ticket, result),
            Asked::Launch(ticket) => {
                self.launch_answered(server, ticket, &result, states);
                Vec::new()
            }
            Asked::Search(ticket) => {
                self.search_answered(server, ticket, &result, states);
                Vec::new()
            }
        };
        commands.extend(self.settle_photos(states));
        commands
    }

    /// Response to a [`Command::Request`]: its `ack` comes here when its
    /// purpose waits for it ([`Purpose::wants_ack`]), a refusal always;
    /// the screen share is then aligned again.
    pub(crate) fn request_answered(
        &mut self,
        server: ServerId,
        purpose: Purpose,
        result: Result<(), RequestError>,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let mut commands = match (purpose, result) {
            (Purpose::SendFiles(send), result) => self.files_posted(send, result),
            (Purpose::Gif(why), result) => self.gif_answered(server, why, result),
            (Purpose::Profile(part), result) => self.profile_answered(server, part, result, states),
            (Purpose::Share(why), Ok(())) => self.share_acked(server, why),
            (Purpose::Share(why), Err(error)) => self.share_failed(why, &error),
            (Purpose::Card(_), Ok(())) => self.card_acked(server),
            (Purpose::Choice(choice), result) => self.choice_answered(server, choice, result),
            (Purpose::PreviewSettings(why), result) => {
                self.preview_settings_answered(server, why, result)
            }
            (Purpose::VideoLimits, result) => self.video_limits_answered(server, result, states),
            (Purpose::ServerPhoto(step), result) => {
                self.server_photo_answered(server, step, result)
            }
            (Purpose::ServerTheme(ticket), result) => {
                self.theme_change_answered(server, ticket, result);
                Vec::new()
            }
            (Purpose::Rename(target, ticket), result) => {
                self.name_answered((target, ticket), result)
            }
            (Purpose::Playback, Err(error)) => {
                tracing::debug!("video player: request refused: {error}");
                self.playback_refused()
            }
            (Purpose::PlaybackOrder(ticket), result) => {
                self.playback_order_answered(ticket, result);
                Vec::new()
            }
            (Purpose::Admin(AdminAction::CreateRole), Err(error)) => {
                self.role_not_created(server, &error, states)
            }
            (Purpose::SeeAs(ticket), Err(error)) => self.access_refused(server, ticket, error),
            (Purpose::ScopeSettings(ticket), Err(error)) => {
                self.scope_settings_refused(server, ticket, error)
            }
            (Purpose::Change(change), Ok(())) => self.change_applied(server, &change.request),
            (Purpose::Change(change), Err(error)) => {
                self.change_refused(server, *change, error, states)
            }
            (other, Err(error)) => self.request_refused(server, other, &error, states),
            (_, Ok(())) => Vec::new(),
        };
        commands.extend(self.share_reconcile(states));
        commands
    }
}
