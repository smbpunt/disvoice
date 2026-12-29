//! Card of a member (F306 to F311), computed from the open card, its
//! server's state and what [`card_actions`] offers: the view decides no right.

mod place;
mod types;

#[cfg(test)]
pub(crate) use place::CARD_WIDTH;
pub(super) use place::place;
pub use place::{CardEdge, CardPlacement};
pub use types::{
    CardAdminView, CardButtonView, CardDirectView, CardLinkView, CardStepView, MemberCardView,
};

use chrono::{DateTime, Utc};
use disvoice_protocol::{DirectAvailability, Profile, Status, UserId};

use super::super::intent::{BanChoice, DirectIntent, Intent, MemberCardIntent, Slider};
use super::super::model::AppModel;
use super::super::model::member_card::rights::{
    CardAction, Whose, card_actions, direct_availability,
};
use super::super::model::member_card::{CardStep, Fetched, MemberCard};
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::moderation::ModerationView;
use super::{field_view, moderation, panels};
use crate::i18n::{
    AdminLabel, AdminText, CommonLabel, DirectLabel, DirectText, Lang, MemberCardLabel,
    MemberCardText, PresenceLabel, ProfileLabel, SettingsLabel, VoiceLabel,
};
use crate::profile::link_address;
use crate::state::ServerState;

/// The open card, if its server is still known.
pub(super) fn view(
    model: &AppModel,
    card: &MemberCard,
    states: &dyn ServerStates,
) -> Option<MemberCardView> {
    let state = states.state(card.server)?;
    let lang = model.lang();
    let profile = card.profile.profile();
    let actions = card_actions(card, state);
    let nickname = nickname(state, card.user, profile);
    let status = match Whose::of(state, card.user) {
        Whose::Mine => Some(model.status_now(states)),
        Whose::Other => shown_status(state, card.user),
    };
    let (direct, block) = direct_actions(state, card, (&actions, &nickname), lang);
    let volume = actions.contains(&CardAction::Volume).then(|| {
        let label = SettingsLabel::UserVolumeSlider.text(lang);
        panels::slider(model, Slider::UserVolume(card.user), label)
    });
    Some(MemberCardView {
        placement: place(card.anchor),
        user: card.user,
        monogram: Monogram::of(&nickname),
        photo: model.photo_key(state, (card.server, card.user), card.read_avatar()),
        status,
        status_label: status_label(status, lang),
        tagline: profile.and_then(|profile| profile.tagline.as_ref().map(ToString::to_string)),
        links: links(profile, &actions, lang),
        facts: profile
            .map(|profile| facts(profile, model, lang))
            .unwrap_or_default(),
        loading: loading(card, lang),
        server_muted: state
            .is_server_muted(card.user)
            .then(|| VoiceLabel::MicMutedByAdmin.text(lang).to_owned()),
        volume,
        edit_mine: actions.contains(&CardAction::EditMine).then(|| {
            let label = MemberCardLabel::EditMine.text(lang);
            button(label, MemberCardIntent::EditMine)
        }),
        direct,
        block,
        voice: voice(state, card.user, &actions, lang),
        admin: admin(&actions, lang),
        step: step(card, &nickname, lang),
        close: button(MemberCardLabel::Close.text(lang), MemberCardIntent::Close),
        nickname,
    })
}

/// "Send a direct message" and « Bloquer », as `actions` offers them.
fn direct_actions(
    state: &ServerState,
    card: &MemberCard,
    (actions, nickname): (&[CardAction], &str),
    lang: Lang,
) -> (Option<CardDirectView>, Option<CardButtonView>) {
    let offers = |action| actions.contains(&action);
    (
        offers(CardAction::SendDirect).then(|| direct(card, nickname, lang)),
        offers(CardAction::Block).then(|| block(state, card, lang)),
    )
}

/// "Send a direct message", greyed with its reason as the server
/// computed it for me (F332, F339, F378); a block is never shown.
fn direct(card: &MemberCard, nickname: &str, lang: Lang) -> CardDirectView {
    let why = match direct_availability(card) {
        DirectAvailability::Available => None,
        DirectAvailability::Refused => Some(DirectText::Refuses(nickname.to_owned())),
        DirectAvailability::Banned => Some(DirectText::CannotWrite(nickname.to_owned())),
    };
    CardDirectView {
        label: DirectLabel::SendDirect.text(lang).to_owned(),
        intent: why
            .is_none()
            .then_some(Intent::MemberCard(MemberCardIntent::SendDirect)),
        why: why.map(|why| why.text(lang)),
    }
}

/// « Bloquer », or « Débloquer » for a member I blocked (F335).
fn block(state: &ServerState, card: &MemberCard, lang: Lang) -> CardButtonView {
    let target = (card.server, card.user);
    let (label, intent) = if state.blocks(card.user) {
        (
            DirectLabel::Unblock,
            DirectIntent::Unblock(target.0, target.1),
        )
    } else {
        (DirectLabel::Block, DirectIntent::Block(target.0, target.1))
    };
    CardButtonView {
        label: label.text(lang).to_owned(),
        intent: Intent::Direct(intent),
    }
}

/// Voice actions: the microphone cut for a member seen connected, moving
/// and removal in voice.
fn voice(
    state: &ServerState,
    user: UserId,
    actions: &[CardAction],
    lang: Lang,
) -> Option<ModerationView> {
    let voice = state
        .voice_channel_of(user)
        .filter(|_| actions.contains(&CardAction::Voice));
    actions
        .contains(&CardAction::Mute)
        .then(|| moderation::menu(state, user, voice, lang))
}

/// Nickname of the profile, otherwise the one the state holds.
fn nickname(state: &ServerState, user: UserId, profile: Option<&Profile>) -> String {
    profile
        .map(|profile| profile.nickname.to_string())
        .or_else(|| state.nickname_of(user).map(ToString::to_string))
        .unwrap_or_default()
}

/// Status another member shows: theirs if they are in the online list,
/// otherwise none, offline or Invisible alike (F286, F309).
pub(super) fn shown_status(state: &ServerState, user: UserId) -> Option<Status> {
    state
        .users()
        .iter()
        .find(|online| online.user_id == user)
        .map(|online| online.status)
}

fn status_label(status: Option<Status>, lang: Lang) -> String {
    match status {
        Some(status) => PresenceLabel::Status(status).text(lang).to_owned(),
        None => MemberCardLabel::Offline.text(lang).to_owned(),
    }
}

/// "Member since…", role and number of messages (F307).
fn facts(profile: &Profile, model: &AppModel, lang: Lang) -> Vec<String> {
    let since = DateTime::<Utc>::from_timestamp_millis(profile.member_since.0)
        .map(|utc| {
            let pattern = MemberCardLabel::DatePattern.text(lang);
            model.zone.local(utc).format(pattern).to_string()
        })
        .unwrap_or_default();
    vec![
        MemberCardText::MemberSince(since).text(lang),
        MemberCardLabel::Role(profile.role).text(lang).to_owned(),
        MemberCardText::Messages(profile.message_count.get()).text(lang),
    ]
}

/// Profile awaited or refused.
fn loading(card: &MemberCard, lang: Lang) -> Option<String> {
    match &card.profile {
        Fetched::Waiting => Some(MemberCardLabel::Loading.text(lang).to_owned()),
        Fetched::Failed(reason) => Some(reason.text(lang).to_owned()),
        Fetched::Shown(_) => None,
    }
}

/// The links, each with its warning first and, for an admin, its removal.
fn links(profile: Option<&Profile>, actions: &[CardAction], lang: Lang) -> Vec<CardLinkView> {
    let Some(profile) = profile else {
        return Vec::new();
    };
    let removable = actions.contains(&CardAction::RemoveLink);
    profile
        .links
        .as_slice()
        .iter()
        .map(|link| CardLinkView {
            site: link.site,
            site_name: MemberCardLabel::Site(link.site).text(lang).to_owned(),
            handle: link.handle.to_string(),
            open: Intent::MemberCard(MemberCardIntent::AskLink(link.clone())),
            remove: removable.then(|| {
                button(
                    MemberCardLabel::RemoveLink.text(lang),
                    MemberCardIntent::RemoveLink(link.clone()),
                )
            }),
        })
        .collect()
}

/// Admin actions other than voice and links, in the card's order.
fn admin(actions: &[CardAction], lang: Lang) -> Option<CardAdminView> {
    let buttons: Vec<CardButtonView> = actions
        .iter()
        .filter_map(|action| {
            let (label, intent) = match action {
                CardAction::Kick => (AdminLabel::KickButton.text(lang), MemberCardIntent::Kick),
                CardAction::Ban => (AdminLabel::StartBan.text(lang), MemberCardIntent::StartBan),
                CardAction::Role(role) => (
                    AdminLabel::GiveRole(*role).text(lang),
                    MemberCardIntent::SetRole(*role),
                ),
                CardAction::Rename => (
                    MemberCardLabel::Rename.text(lang),
                    MemberCardIntent::StartRename,
                ),
                CardAction::ClearTagline => (
                    MemberCardLabel::ClearTagline.text(lang),
                    MemberCardIntent::ClearTagline,
                ),
                CardAction::RemoveAvatar => (
                    MemberCardLabel::RemoveAvatar.text(lang),
                    MemberCardIntent::RemoveAvatar,
                ),
                CardAction::EditMine
                | CardAction::SendDirect
                | CardAction::Block
                | CardAction::Volume
                | CardAction::Mute
                | CardAction::Voice
                | CardAction::RemoveLink => return None,
            };
            Some(button(label, intent))
        })
        .collect();
    (!buttons.is_empty()).then(|| CardAdminView {
        title: MemberCardLabel::AdminTitle.text(lang).to_owned(),
        buttons,
    })
}

/// Step in progress, with its buttons.
fn step(card: &MemberCard, nickname: &str, lang: Lang) -> Option<CardStepView> {
    let cancel = || button(CommonLabel::Cancel.text(lang), MemberCardIntent::Back);
    match &card.step {
        CardStep::Idle => None,
        CardStep::Link(link) => Some(CardStepView::Link(super::LinkWarningView {
            question: MemberCardLabel::OpenLinkQuestion.text(lang).to_owned(),
            address: link_address(link),
            open: button(
                MemberCardLabel::Open.text(lang),
                MemberCardIntent::LinkOpened,
            ),
            cancel: cancel(),
        })),
        CardStep::Rename(field) => Some(CardStepView::Rename {
            field: field_view(field),
            placeholder: MemberCardLabel::NewNickname.text(lang).to_owned(),
            confirm: button(
                CommonLabel::Rename.text(lang),
                MemberCardIntent::ConfirmRename,
            ),
            cancel: cancel(),
        }),
        CardStep::Kick => Some(CardStepView::Confirm {
            question: AdminText::ConfirmKick(nickname.to_owned()).text(lang),
            confirm: button(
                AdminLabel::KickButton.text(lang),
                MemberCardIntent::ConfirmKick,
            ),
            cancel: cancel(),
        }),
        CardStep::Ban => Some(ban_choices(nickname, cancel(), lang)),
        CardStep::ConfirmBan(choice) => Some(ban_confirm(*choice, nickname, cancel(), lang)),
        CardStep::RemoveAvatar => Some(CardStepView::Confirm {
            question: ProfileLabel::RemovePhotoQuestion.text(lang).to_owned(),
            confirm: button(
                ProfileLabel::Remove.text(lang),
                MemberCardIntent::ConfirmRemoveAvatar,
            ),
            cancel: cancel(),
        }),
    }
}

/// Ban durations to choose from, the custom one left to "Members".
fn ban_choices(nickname: &str, cancel: CardButtonView, lang: Lang) -> CardStepView {
    CardStepView::Ban {
        question: AdminText::BanWho(nickname.to_owned()).text(lang),
        choices: BanChoice::ALL
            .into_iter()
            .filter(|choice| *choice != BanChoice::Custom)
            .map(|choice| {
                button(
                    AdminLabel::BanChoice(choice).text(lang),
                    MemberCardIntent::Ban(choice),
                )
            })
            .collect(),
        cancel,
    }
}

/// Ban for the duration chosen, to confirm.
fn ban_confirm(
    choice: BanChoice,
    nickname: &str,
    cancel: CardButtonView,
    lang: Lang,
) -> CardStepView {
    CardStepView::Confirm {
        question: MemberCardText::ConfirmBan {
            nickname: nickname.to_owned(),
            duration: AdminLabel::BanChoice(choice).text(lang).to_owned(),
        }
        .text(lang),
        confirm: button(
            AdminLabel::ConfirmBan.text(lang),
            MemberCardIntent::ConfirmBan,
        ),
        cancel,
    }
}

fn button(label: &str, intent: MemberCardIntent) -> CardButtonView {
    CardButtonView {
        label: label.to_owned(),
        intent: Intent::MemberCard(intent),
    }
}
