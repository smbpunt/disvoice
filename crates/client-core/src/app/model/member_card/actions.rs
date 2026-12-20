//! Actions of the open card: a link behind its warning (F295), "Edit my
//! profile" (F310) and the admin actions (F283, F296, F302, F310), each
//! sent only if [`card_actions`] offers it; the server remains the judge.

use disvoice_protocol::{ClientMessage, Nickname, ProfileLink, ProfileRequest, Role};

use super::super::super::command::{Command, Purpose};
use super::super::super::field_text::FieldText;
use super::super::super::intent::SettingsTab;
use super::super::super::panels::admin::ban_duration;
use super::super::super::states::ServerStates;
use super::super::AppModel;
use super::rights::{CardAction, card_actions};
use super::{CardPurpose, CardStep, MemberCard};
use crate::i18n::{AdminAction, CardRemoval, ProfileText, ServersLabel, Translated};

impl AppModel {
    /// Is `action` offered by the open card now?
    pub(crate) fn card_offers(&self, action: CardAction, states: &dyn ServerStates) -> bool {
        self.card()
            .and_then(|card| Some(card_actions(card, states.state(card.server)?)))
            .is_some_and(|actions| actions.contains(&action))
    }

    /// Click on a link of the card: the warning with its address comes
    /// first (F295), unless a modified nickname is being typed.
    pub(super) fn ask_link(&mut self, link: ProfileLink) {
        let Some(card) = self.card_mut().filter(|card| !card.typing()) else {
            return;
        };
        if let Some(link) = listed(card, &link) {
            card.step = CardStep::Link(link);
        }
    }

    /// "Edit my profile": the card gives way to the settings page, on the
    /// tab of my profile on the card's server, the displayed one or the
    /// one of the home entry (F310).
    pub(super) fn edit_mine(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if !self.card_offers(CardAction::EditMine, states) {
            return Vec::new();
        }
        let server = self.card().map(|card| card.server);
        self.close_panel();
        let mut commands = self.open_settings();
        commands.extend(self.show_settings_tab_on(SettingsTab::Profile, server, states));
        commands
    }

    /// Shows the nickname input, filled with the current nickname (F283).
    pub(super) fn start_rename(&mut self, states: &dyn ServerStates) {
        if !self.card_offers(CardAction::Rename, states) {
            return;
        }
        let current = self
            .card()
            .and_then(|card| card.profile.profile())
            .map(|profile| profile.nickname.to_string())
            .unwrap_or_default();
        let field = FieldText::written(&current, &mut self.revisions);
        if let Some(card) = self.card_mut() {
            card.step = CardStep::Rename(field);
        }
    }

    /// Shows a step that asks for a choice or a confirmation, if its
    /// action is offered.
    pub(super) fn enter_step(
        &mut self,
        step: CardStep,
        action: CardAction,
        states: &dyn ServerStates,
    ) {
        if self.card_offers(action, states)
            && let Some(card) = self.card_mut()
        {
            card.step = step;
        }
    }

    /// Sends the typed nickname (F283); one that cannot be a nickname is
    /// said in the banner. The input stays until the `ack`, to be
    /// corrected after a refusal.
    pub(super) fn confirm_rename(&mut self, states: &dyn ServerStates) -> Vec<Command> {
        if !self.card_offers(CardAction::Rename, states) {
            return Vec::new();
        }
        let Some(card) = self.card_mut() else {
            return Vec::new();
        };
        let CardStep::Rename(field) = &card.step else {
            return Vec::new();
        };
        let Ok(nickname) = Nickname::new(field.text().trim()) else {
            self.notice = Some(Translated::new(|lang| {
                let reason = ServersLabel::NicknameInvalid.text(lang).to_owned();
                ProfileText::NicknameFailed(reason).text(lang)
            }));
            return Vec::new();
        };
        let (server, user_id) = (card.server, card.user);
        vec![Command::Request {
            server,
            message: ClientMessage::Profile(ProfileRequest::SetNickname { user_id, nickname }),
            purpose: Purpose::Card(CardPurpose::Rename),
        }]
    }

    /// Kick, ban, role and removals from the profile, if offered.
    pub(super) fn card_request(
        &mut self,
        asked: CardRequest,
        states: &dyn ServerStates,
    ) -> Vec<Command> {
        let Some(card) = self.card() else {
            return Vec::new();
        };
        let Some(state) = states.state(card.server) else {
            return Vec::new();
        };
        let offered = card_actions(card, state);
        let Some((message, purpose)) = request(card, asked, &offered) else {
            return Vec::new();
        };
        let server = card.server;
        if let Some(card) = self.card_mut() {
            card.step = CardStep::Idle;
        }
        vec![Command::Request {
            server,
            message,
            purpose,
        }]
    }
}

/// A request the card sends to the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum CardRequest {
    /// Confirmed kick.
    Kick,
    /// Confirmed ban, for the duration of the step (never the custom one,
    /// typed in "Members").
    Ban,
    /// Give this role.
    Role(Role),
    /// Clear the tagline.
    Tagline,
    /// Remove this link, if it is still in the profile.
    Link(ProfileLink),
    /// Remove the picture.
    Avatar,
}

/// Request of an action of the card, if it is offered (and confirmed,
/// for a kick, a ban or the removal of the picture).
fn request(
    card: &MemberCard,
    asked: CardRequest,
    offered: &[CardAction],
) -> Option<(ClientMessage, Purpose)> {
    let user_id = card.user;
    let (needed, message, purpose) = match asked {
        CardRequest::Kick => {
            if card.step != CardStep::Kick {
                return None;
            }
            let message = ClientMessage::Kick { user_id };
            (CardAction::Kick, message, Purpose::Admin(AdminAction::Kick))
        }
        CardRequest::Ban => {
            let CardStep::ConfirmBan(choice) = card.step else {
                return None;
            };
            let duration = ban_duration(choice, "").ok()?;
            let message = ClientMessage::Ban { user_id, duration };
            (CardAction::Ban, message, Purpose::Admin(AdminAction::Ban))
        }
        CardRequest::Role(role) => {
            let message = ClientMessage::SetRole { user_id, role };
            let purpose = Purpose::Card(CardPurpose::Role);
            (CardAction::Role(role), message, purpose)
        }
        CardRequest::Tagline | CardRequest::Link(_) | CardRequest::Avatar => {
            removal_request(card, asked)?
        }
    };
    offered.contains(&needed).then_some((message, purpose))
}

/// Removal from the profile (F296, F302): the right it needs, its
/// message and its purpose.
fn removal_request(
    card: &MemberCard,
    asked: CardRequest,
) -> Option<(CardAction, ClientMessage, Purpose)> {
    let user_id = card.user;
    let (needed, request, removal) = match asked {
        CardRequest::Tagline => (
            CardAction::ClearTagline,
            ProfileRequest::ClearTagline { user_id },
            CardRemoval::Tagline,
        ),
        CardRequest::Link(link) => {
            let link = listed(card, &link)?;
            let request = ProfileRequest::RemoveLink { user_id, link };
            (CardAction::RemoveLink, request, CardRemoval::Link)
        }
        CardRequest::Avatar if card.step != CardStep::RemoveAvatar => return None,
        CardRequest::Avatar => (
            CardAction::RemoveAvatar,
            ProfileRequest::RemoveAvatar { user_id },
            CardRemoval::Avatar,
        ),
        CardRequest::Kick | CardRequest::Ban | CardRequest::Role(_) => return None,
    };
    let message = ClientMessage::Profile(request);
    Some((
        needed,
        message,
        Purpose::Card(CardPurpose::Removal(removal)),
    ))
}

/// `link`, as the profile shown holds it, if it is still there.
fn listed(card: &MemberCard, link: &ProfileLink) -> Option<ProfileLink> {
    let links = card.profile.profile()?.links.as_slice();
    links.iter().find(|listed| listed.same_as(link)).cloned()
}
