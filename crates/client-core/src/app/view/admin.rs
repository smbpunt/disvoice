//! Menu d'administration à l'écran (F13, F26, F40, F41, F57, F73, F119) :
//! catégories et canaux avec ce qu'on peut en faire, membres en ligne, nom
//! et mot de passe du serveur.

use disvoice_protocol::{
    ChannelAudience, ChannelInfo, ChannelKind, HistoryMode, Role, ServerAccess, SharePolicy,
};

use super::super::intent::{AdminIntent, AdminTarget, BanChoice, Step};
use super::super::panels::admin::{
    AdminPanel, BanDraft, Pending, moved, next_share, other_audience, other_history, step_bitrate,
};
use super::super::states::ServerStates;
use super::panel_types::{
    AdminCategoryView, AdminChannelView, AdminMemberView, AdminView, BanOption, BanView,
    ChannelSettingView, ParentOption, RoleChange,
};
use super::{channels, field_view, voice};
use crate::state::ServerState;

pub(super) fn view(panel: &AdminPanel, states: &dyn ServerStates) -> Option<AdminView> {
    let state = states.state(panel.server)?;
    let renaming = panel.rename.as_ref().map(|(target, _)| *target);
    Some(AdminView {
        title: state.name().to_string(),
        tab: panel.tab,
        error: panel.error.clone(),
        confirm: panel.pending.map(|pending| confirm_text(pending, state)),
        new_category: field_view(&panel.new_category),
        new_channel: field_view(&panel.new_channel),
        new_kind: panel.new_kind,
        parents: parents(panel, state),
        categories: categories(state, renaming),
        channels: state
            .channels()
            .iter()
            .map(|channel| channel_view(state, channel, renaming))
            .collect(),
        rename: panel.rename.as_ref().map(|(_, text)| field_view(text)),
        members: members(state),
        ban: panel.ban.as_ref().map(|draft| ban_view(draft, state)),
        server_name: field_view(&panel.server_name),
        server_password: field_view(&panel.server_password),
        access: match state.access() {
            ServerAccess::Public => "Serveur public".to_owned(),
            ServerAccess::PasswordProtected => "Serveur protégé par mot de passe".to_owned(),
        },
    })
}

fn confirm_text(pending: Pending, state: &ServerState) -> String {
    match pending {
        Pending::Delete(AdminTarget::Category(id)) => {
            let name = state
                .categories()
                .iter()
                .find(|category| category.id == id)
                .map_or_else(String::new, |category| category.name.to_string());
            format!("Supprimer la catégorie « {name} » ? Ses canaux passeront hors catégorie.")
        }
        Pending::Delete(AdminTarget::Channel(id)) => {
            let name = state
                .channels()
                .iter()
                .find(|channel| channel.id == id)
                .map_or_else(String::new, |channel| channel.name.to_string());
            format!("Supprimer le canal « {name} » et tout son historique ?")
        }
        Pending::Kick(user) => format!(
            "Expulser {} ? Il pourra revenir.",
            voice::nickname(state, user)
        ),
    }
}

fn parents(panel: &AdminPanel, state: &ServerState) -> Vec<ParentOption> {
    let loose = ParentOption {
        id: None,
        name: "Hors catégorie".to_owned(),
        selected: panel.new_parent.is_none(),
    };
    std::iter::once(loose)
        .chain(state.categories().iter().map(|category| ParentOption {
            id: Some(category.id),
            name: category.name.to_string(),
            selected: panel.new_parent == Some(category.id),
        }))
        .collect()
}

fn categories(state: &ServerState, renaming: Option<AdminTarget>) -> Vec<AdminCategoryView> {
    let count = state.categories().len();
    state
        .categories()
        .iter()
        .enumerate()
        .map(|(index, category)| AdminCategoryView {
            id: category.id,
            name: category.name.to_string(),
            renaming: renaming == Some(AdminTarget::Category(category.id)),
            can_up: moved(index, count, Step::Down).is_some(),
            can_down: moved(index, count, Step::Up).is_some(),
        })
        .collect()
}

fn channel_view(
    state: &ServerState,
    channel: &ChannelInfo,
    renaming: Option<AdminTarget>,
) -> AdminChannelView {
    let siblings: Vec<_> = state
        .channels()
        .iter()
        .filter(|other| other.category_id == channel.category_id)
        .map(|other| other.id)
        .collect();
    let index = siblings
        .iter()
        .position(|id| *id == channel.id)
        .unwrap_or_default();
    let (bitrate, share) = match channel.kind {
        ChannelKind::Voice { bitrate, share } => (Some(bitrate), Some(share)),
        ChannelKind::Text => (None, None),
    };
    let category = channel
        .category_id
        .and_then(|id| state.categories().iter().find(|category| category.id == id))
        .map_or_else(
            || "Hors catégorie".to_owned(),
            |category| category.name.to_string(),
        );
    AdminChannelView {
        id: channel.id,
        name: channel.name.to_string(),
        kind: channels::kind(&channel.kind),
        category,
        bitrate: bitrate.map(|bitrate| format!("{} kbit/s", bitrate.kbps())),
        can_slower: bitrate.and_then(|b| step_bitrate(b, Step::Down)).is_some(),
        can_faster: bitrate.and_then(|b| step_bitrate(b, Step::Up)).is_some(),
        history: history_setting(channel),
        audience: audience_setting(channel),
        share: share.map(|share| share_setting(channel, share)),
        renaming: renaming == Some(AdminTarget::Channel(channel.id)),
        can_up: moved(index, siblings.len(), Step::Down).is_some(),
        can_down: moved(index, siblings.len(), Step::Up).is_some(),
    }
}

/// Historique d'un canal (F57).
fn history_setting(channel: &ChannelInfo) -> ChannelSettingView {
    let label = match channel.history {
        HistoryMode::Full => "Historique complet",
        HistoryMode::SinceJoin => "Historique depuis l'arrivée",
    };
    ChannelSettingView {
        label: label.to_owned(),
        highlighted: channel.history != HistoryMode::default(),
        action: AdminIntent::SetChannelHistory(channel.id, other_history(channel.history)),
    }
}

/// Accès à un canal (F73).
fn audience_setting(channel: &ChannelInfo) -> ChannelSettingView {
    let label = match channel.audience {
        ChannelAudience::Everyone => "Pour tous",
        ChannelAudience::Admins => "Réservé aux admins",
    };
    ChannelSettingView {
        label: label.to_owned(),
        highlighted: channel.audience != ChannelAudience::default(),
        action: AdminIntent::SetChannelAudience(channel.id, other_audience(channel.audience)),
    }
}

/// Droit de partager l'écran d'un canal vocal (F119).
fn share_setting(channel: &ChannelInfo, share: SharePolicy) -> ChannelSettingView {
    let label = match share {
        SharePolicy::Everyone => "Partage d'écran : tout le monde",
        SharePolicy::Admins => "Partage d'écran : admins seulement",
        SharePolicy::Nobody => "Partage d'écran : personne",
    };
    ChannelSettingView {
        label: label.to_owned(),
        highlighted: share != SharePolicy::default(),
        action: AdminIntent::SetChannelShare(channel.id, next_share(share)),
    }
}

fn members(state: &ServerState) -> Vec<AdminMemberView> {
    state
        .users()
        .iter()
        .map(|user| {
            let me = user.user_id == state.user_id();
            let role = super::role_label(user.role);
            let role_change = match user.role {
                Role::Admin => RoleChange {
                    label: "Rétrograder".to_owned(),
                    role: Role::Member,
                },
                Role::Member => RoleChange {
                    label: "Promouvoir".to_owned(),
                    role: Role::Admin,
                },
            };
            AdminMemberView {
                id: user.user_id,
                nickname: user.nickname.to_string(),
                role: if me {
                    format!("{role} (vous)")
                } else {
                    role.to_owned()
                },
                role_change,
                me,
            }
        })
        .collect()
}

fn ban_view(draft: &BanDraft, state: &ServerState) -> BanView {
    BanView {
        nickname: voice::nickname(state, draft.user),
        choices: BanChoice::ALL
            .into_iter()
            .map(|choice| BanOption {
                choice,
                label: ban_label(choice).to_owned(),
                selected: draft.choice == choice,
            })
            .collect(),
        custom: (draft.choice == BanChoice::Custom).then(|| field_view(&draft.custom)),
        error: draft.error.clone(),
    }
}

fn ban_label(choice: BanChoice) -> &'static str {
    match choice {
        BanChoice::Hour => "1 heure",
        BanChoice::Day => "1 jour",
        BanChoice::Week => "7 jours",
        BanChoice::Month => "30 jours",
        BanChoice::Custom => "Autre durée",
        BanChoice::Permanent => "Définitif",
    }
}
