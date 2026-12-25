//! Administration menu on screen (F13, F26, F40, F41, F57, F73, F119,
//! F199, F236, F469):
//! categories and channels with what can be done with them, online members, server
//! name and password.

use disvoice_protocol::{
    ChannelAudience, ChannelFormatting, ChannelInfo, ChannelKind, FilePolicy, HistoryMode, Role,
    SharePolicy,
};

use super::super::intent::{AdminIntent, AdminTab, AdminTarget, BanChoice, Step};
use super::super::model::transfers::channel_files::next_policy;
use super::super::panels::admin::{
    AdminPanel, BanDraft, Pending, moved, next_share, other_audience, other_formatting,
    other_history, step_bitrate,
};
use super::super::states::ServerStates;
use super::admin_types::{
    AdminCategoryView, AdminChannelView, AdminMemberView, AdminView, BanOption, BanView,
    ChannelSettingView, ParentOption, RoleChange,
};
use super::{
    channels, field_view, preview_settings, priority_settings, storage, video_admin, voice,
};
use crate::i18n::{
    AdminLabel, AdminText, FormattingLabel, Lang, ServersLabel, TransferLabel, VoiceText,
};
use crate::state::ServerState;

pub(super) fn view(
    model: &super::super::model::AppModel,
    panel: &AdminPanel,
    states: &dyn ServerStates,
) -> Option<AdminView> {
    let (zone, lang) = (model.zone, model.lang());
    let state = states.state(panel.server)?;
    let renaming = panel.rename.as_ref().map(|(target, _)| *target);
    Some(AdminView {
        title: state.name().to_string(),
        tab: panel.tab,
        error: panel
            .error
            .as_ref()
            .map(|error| error.text(lang).to_owned()),
        confirm: panel
            .pending
            .map(|pending| confirm_text(pending, state).text(lang)),
        new_category: field_view(&panel.new_category),
        new_channel: field_view(&panel.new_channel),
        new_kind: panel.new_kind,
        parents: parents(panel, state, lang),
        categories: categories(state, renaming),
        channels: state
            .channels()
            .iter()
            .map(|channel| channel_view(model, state, channel, renaming))
            .collect(),
        rename: panel.rename.as_ref().map(|(_, text)| field_view(text)),
        members: members(state, lang),
        ban: panel.ban.as_ref().map(|draft| ban_view(draft, state, lang)),
        server_name: field_view(&panel.server_name),
        server_password: field_view(&panel.server_password),
        access: AdminLabel::Access(state.access()).text(lang).to_owned(),
        attenuation: priority_settings::attenuation(state, lang),
        video_limits: (panel.tab == AdminTab::Server).then(|| video_admin::limits(model, state)),
        gifs: super::gifs::admin_gifs(model, panel, state, lang),
        storage: (panel.tab == AdminTab::Storage).then(|| storage::tab(panel, state, zone, lang)),
        removal: storage::removal(panel, state, lang),
        retention: storage::retention_editor(panel, lang),
        link_previews: preview_settings::tab(panel, state, lang),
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

fn parents(panel: &AdminPanel, state: &ServerState, lang: Lang) -> Vec<ParentOption> {
    let loose = ParentOption {
        id: None,
        name: AdminLabel::NoCategory.text(lang).to_owned(),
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
    model: &super::super::model::AppModel,
    state: &ServerState,
    channel: &ChannelInfo,
    renaming: Option<AdminTarget>,
) -> AdminChannelView {
    let lang = model.lang();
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
    let (bitrate, share, webcam) = match channel.kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
        } => (Some(bitrate), Some(share), Some(webcam)),
        ChannelKind::Text => (None, None, None),
    };
    AdminChannelView {
        id: channel.id,
        name: channel.name.to_string(),
        kind: channels::kind(&channel.kind),
        category: category_name(state, channel, lang),
        bitrate: bitrate.map(|bitrate| format!("{} kbit/s", bitrate.kbps())),
        can_slower: bitrate.and_then(|b| step_bitrate(b, Step::Down)).is_some(),
        can_faster: bitrate.and_then(|b| step_bitrate(b, Step::Up)).is_some(),
        history: history_setting(channel, lang),
        audience: audience_setting(channel, lang),
        formatting: formatting_setting(channel, lang),
        files: files_setting(channel, lang),
        share: share.map(|share| share_setting(channel, share, lang)),
        webcam: webcam.map(|right| video_admin::channel_webcam(model, channel.id, right)),
        retention: storage::retention_setting(channel, lang),
        renaming: renaming == Some(AdminTarget::Channel(channel.id)),
        can_up: moved(index, siblings.len(), Step::Down).is_some(),
        can_down: moved(index, siblings.len(), Step::Up).is_some(),
    }
}

/// Name of the category of a channel, or "No category".
fn category_name(state: &ServerState, channel: &ChannelInfo, lang: Lang) -> String {
    channel
        .category_id
        .and_then(|id| state.categories().iter().find(|category| category.id == id))
        .map_or_else(
            || AdminLabel::NoCategory.text(lang).to_owned(),
            |category| category.name.to_string(),
        )
}

/// History of a channel (F57).
fn history_setting(channel: &ChannelInfo, lang: Lang) -> ChannelSettingView {
    ChannelSettingView {
        label: AdminLabel::HistoryMode(channel.history)
            .text(lang)
            .to_owned(),
        highlighted: channel.history != HistoryMode::default(),
        action: AdminIntent::SetChannelHistory(channel.id, other_history(channel.history)),
    }
}

/// Access to a channel (F73).
fn audience_setting(channel: &ChannelInfo, lang: Lang) -> ChannelSettingView {
    ChannelSettingView {
        label: AdminLabel::ChannelAudience(channel.audience)
            .text(lang)
            .to_owned(),
        highlighted: channel.audience != ChannelAudience::default(),
        action: AdminIntent::SetChannelAudience(channel.id, other_audience(channel.audience)),
    }
}

/// Chat formatting of a channel, text or voice (F199).
fn formatting_setting(channel: &ChannelInfo, lang: Lang) -> ChannelSettingView {
    ChannelSettingView {
        label: FormattingLabel::Setting(channel.formatting)
            .text(lang)
            .to_owned(),
        highlighted: channel.formatting != ChannelFormatting::default(),
        action: AdminIntent::SetChannelFormatting(channel.id, other_formatting(channel.formatting)),
    }
}

/// Who may send files in a channel (F236).
fn files_setting(channel: &ChannelInfo, lang: Lang) -> ChannelSettingView {
    ChannelSettingView {
        label: TransferLabel::Policy(channel.files).text(lang).to_owned(),
        highlighted: channel.files != FilePolicy::default(),
        action: AdminIntent::SetChannelFiles(channel.id, next_policy(channel.files)),
    }
}

/// Right to share the screen of a voice channel (F119).
fn share_setting(channel: &ChannelInfo, share: SharePolicy, lang: Lang) -> ChannelSettingView {
    ChannelSettingView {
        label: AdminLabel::SharePolicy(share).text(lang).to_owned(),
        highlighted: share != SharePolicy::default(),
        action: AdminIntent::SetChannelShare(channel.id, next_share(share)),
    }
}

fn members(state: &ServerState, lang: Lang) -> Vec<AdminMemberView> {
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
