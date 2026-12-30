//! "Members" tab of the administration menu on screen (F41): online members
//! and the ban being prepared.

use disvoice_protocol::{Role, UserId};

use super::super::super::intent::{BanChoice, CardTarget};
use super::super::super::panels::admin::{AdminPanel, BanDraft};
use super::super::{FieldView, field_view, voice};
use crate::i18n::{AdminLabel, Lang, ServersLabel, VoiceText};
use crate::servers::ServerId;
use crate::state::ServerState;

/// Online user in the administration menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMemberView {
    /// User.
    pub id: UserId,
    /// Their card, which opens over the page (F587).
    pub card: CardTarget,
    /// Nickname.
    pub nickname: String,
    /// Role in full words, "(you)" for oneself.
    pub role: String,
    /// Promotion or demotion offered.
    pub role_change: RoleChange,
    /// The user themselves: neither kick nor ban.
    pub me: bool,
}

/// Role change offered for a member.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleChange {
    /// Button label.
    pub label: String,
    /// Role given.
    pub role: Role,
}

/// Ban duration offered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanOption {
    /// Choice.
    pub choice: BanChoice,
    /// Label.
    pub label: String,
    /// Current choice.
    pub selected: bool,
}

/// Ban being prepared (F41).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BanView {
    /// Targeted nickname.
    pub nickname: String,
    /// Durations offered.
    pub choices: Vec<BanOption>,
    /// Duration typed, displayed for the "other duration" choice.
    pub custom: Option<FieldView>,
    /// Invalid duration.
    pub error: Option<String>,
}

/// "Members" tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminMembersView {
    /// Online users.
    pub members: Vec<AdminMemberView>,
    /// Ban being prepared.
    pub ban: Option<BanView>,
}

pub(super) fn tab(panel: &AdminPanel, state: &ServerState, lang: Lang) -> AdminMembersView {
    AdminMembersView {
        members: members(panel.server, state, lang),
        ban: panel
            .members
            .ban
            .as_ref()
            .map(|draft| ban_view(draft, state, lang)),
    }
}

fn members(server: ServerId, state: &ServerState, lang: Lang) -> Vec<AdminMemberView> {
    state
        .users()
        .iter()
        .map(|user| {
            let me = user.user_id == state.user_id();
            let role_name = ServersLabel::Role(user.role).text(lang);
            let role = match user.role {
                Role::Admin => Role::Member,
                Role::Member => Role::Admin,
            };
            let role_change = RoleChange {
                label: AdminLabel::GiveRole(role).text(lang).to_owned(),
                role,
            };
            AdminMemberView {
                id: user.user_id,
                card: CardTarget::new(server, user.user_id),
                nickname: user.nickname.to_string(),
                role: if me {
                    VoiceText::Me(role_name.to_owned()).text(lang)
                } else {
                    role_name.to_owned()
                },
                role_change,
                me,
            }
        })
        .collect()
}

fn ban_view(draft: &BanDraft, state: &ServerState, lang: Lang) -> BanView {
    BanView {
        nickname: voice::nickname(state, draft.user),
        choices: BanChoice::ALL
            .into_iter()
            .map(|choice| BanOption {
                choice,
                label: AdminLabel::BanChoice(choice).text(lang).to_owned(),
                selected: draft.choice == choice,
            })
            .collect(),
        custom: (draft.choice == BanChoice::Custom).then(|| field_view(&draft.custom)),
        error: draft
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
    }
}
