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

use super::super::arming::{ArmTarget, CardLoss};
use super::super::inline_edit::EditTarget;
use super::super::intent::{BanChoice, CardTarget, DirectIntent, Intent, MemberCardIntent, Slider};
use super::super::model::AppModel;
use super::super::model::member_card::rights::{
    CardAction, Whose, card_actions, direct_availability,
};
use super::super::model::member_card::{CardStep, Fetched, MemberCard, nickname};
use super::super::monogram::Monogram;
use super::super::states::ServerStates;
use super::admin::PillView;
use super::admin::parts::pills;
use super::moderation::ModerationView;
use super::{ConfirmView, NameView, moderation, panels};
use crate::i18n::{
    AdminLabel, AdminText, CommonLabel, DirectLabel, DirectText, GestureLabel, Lang,
    MemberCardLabel, MemberCardText, PresenceLabel, SettingsLabel, VoiceLabel,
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
    let nickname = nickname(card, state).unwrap_or_default();
    let status = match Whose::of(state, card.user) {
        Whose::Mine => Some(model.status_now(states)),
        Whose::Other => shown_status(state, card.user),
    };
    let (direct, block) = direct_actions(state, card, (&actions, &nickname), lang);
    let volume = actions.contains(&CardAction::Volume).then(|| {
        let label = SettingsLabel::UserVolumeSlider.text(lang);
        panels::slider(model, Slider::UserVolume(card.user), label)
    });
    let loss = |loss: Option<CardLoss>| removal(model, card, &actions, loss?);
    Some(MemberCardView {
        placement: place(card.anchor),
        user: card.user,
        monogram: Monogram::of(&nickname),
        photo: model.photo_key(state, (card.server, card.user), card.read_avatar()),
        remove_photo: loss(
            profile
                .and_then(|profile| profile.avatar.clone())
                .map(CardLoss::Photo),
        ),
        status,
        status_label: status_label(status, lang),
        tagline: profile.and_then(|profile| profile.tagline.as_ref().map(ToString::to_string)),
        remove_tagline: loss(
            profile
                .and_then(|profile| profile.tagline.clone())
                .map(CardLoss::Tagline),
        ),
        links: links(profile, loss, lang),
        roles: roles(card, state),
        facts: profile
            .map(|profile| facts(profile, model, lang))
            .unwrap_or_default(),
        loading: loading(card, lang),
        mic_lock: state.mic_lock(card.user).map(|lock| {
            (
                VoiceLabel::of_member(lock).text(lang).to_owned(),
                lock.tone(),
            )
        }),
        volume,
        edit_mine: actions.contains(&CardAction::EditMine).then(|| {
            let label = MemberCardLabel::EditMine.text(lang);
            button(label, MemberCardIntent::EditMine)
        }),
        direct,
        block,
        voice: voice(state, card.user, &actions, lang),
        admin: admin(&actions, loss(Some(CardLoss::Kick)), lang),
        step: step(card, &nickname, lang),
        close: button(MemberCardLabel::Close.text(lang), MemberCardIntent::Close),
        nickname: renamed(model, (card, nickname), &actions),
    })
}

/// The nickname, with its pencil for whoever may change it (F283).
fn renamed(
    model: &AppModel,
    (card, nickname): (&MemberCard, String),
    actions: &[CardAction],
) -> NameView {
    // Not known yet, there is nothing to change.
    let changes = actions.contains(&CardAction::Rename) && !nickname.is_empty();
    let hint = changes.then(|| MemberCardLabel::Rename.text(model.lang()).to_owned());
    model.name_view(nickname, EditTarget::Nickname(card.server, card.user), hint)
}

/// What the card takes away by two presses, for whoever may.
fn removal(
    model: &AppModel,
    card: &MemberCard,
    actions: &[CardAction],
    loss: CardLoss,
) -> Option<ConfirmView> {
    let lang = model.lang();
    let (needed, label) = match &loss {
        CardLoss::Kick => (CardAction::Kick, AdminLabel::KickButton.text(lang)),
        CardLoss::Photo(_) => (
            CardAction::RemoveAvatar,
            MemberCardLabel::RemoveAvatar.text(lang),
        ),
        CardLoss::Tagline(_) => (
            CardAction::ClearTagline,
            MemberCardLabel::ClearTagline.text(lang),
        ),
        CardLoss::Link(_) => (
            CardAction::RemoveLink,
            MemberCardLabel::RemoveLink.text(lang),
        ),
    };
    let (question, hint) = match &loss {
        CardLoss::Kick => (
            GestureLabel::KickQuestion,
            MemberCardLabel::KickHint.text(lang),
        ),
        CardLoss::Photo(_) | CardLoss::Tagline(_) | CardLoss::Link(_) => {
            (GestureLabel::DeleteQuestion, label)
        }
    };
    let target = ArmTarget::Card(CardTarget::new(card.server, card.user), loss);
    let texts = (label, question.text(lang), hint);
    actions
        .contains(&needed)
        .then(|| model.confirm_view(target, texts))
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
        DirectAvailability::Banned | DirectAvailability::Unknown => {
            Some(DirectText::CannotWrite(nickname.to_owned()))
        }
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

/// Their roles: those of the profile, otherwise of the online list.
fn roles(card: &MemberCard, state: &ServerState) -> Vec<PillView> {
    let read = card.profile.profile().map(|profile| &profile.standing);
    let online = || state.online_user(card.user).map(|user| &user.standing);
    let standing = read.or_else(online);
    standing.map_or_else(Vec::new, |standing| pills(state, standing, |_| None))
}

/// "Member since…" and number of messages (F307).
fn facts(profile: &Profile, model: &AppModel, lang: Lang) -> Vec<String> {
    let since = DateTime::<Utc>::from_timestamp_millis(profile.member_since.0)
        .map(|utc| {
            let pattern = MemberCardLabel::DatePattern.text(lang);
            model.zone.local(utc).format(pattern).to_string()
        })
        .unwrap_or_default();
    vec![
        MemberCardText::MemberSince(since).text(lang),
        MemberCardText::Messages(profile.message_count.get()).text(lang),
    ]
}

/// Profile awaited or refused; nothing when it is not for me.
fn loading(card: &MemberCard, lang: Lang) -> Option<String> {
    match &card.profile {
        Fetched::Waiting => Some(MemberCardLabel::Loading.text(lang).to_owned()),
        Fetched::Failed(reason) => Some(reason.text(lang).to_owned()),
        Fetched::Shown(_) | Fetched::Withheld => None,
    }
}

/// The links, each with its warning first and, for an admin, its trash.
fn links(
    profile: Option<&Profile>,
    loss: impl Fn(Option<CardLoss>) -> Option<ConfirmView>,
    lang: Lang,
) -> Vec<CardLinkView> {
    let Some(profile) = profile else {
        return Vec::new();
    };
    profile
        .links
        .as_slice()
        .iter()
        .map(|link| CardLinkView {
            site: link.site,
            site_name: MemberCardLabel::Site(link.site).text(lang).to_owned(),
            handle: link.handle.to_string(),
            open: Intent::MemberCard(MemberCardIntent::AskLink(link.clone())),
            remove: loss(Some(CardLoss::Link(link.clone()))),
        })
        .collect()
}

/// Admin actions other than voice, in the card's order; what is taken away
/// from the profile has its trash beside it.
fn admin(actions: &[CardAction], kick: Option<ConfirmView>, lang: Lang) -> Option<CardAdminView> {
    let buttons: Vec<CardButtonView> = actions
        .iter()
        .filter_map(|action| {
            let (label, intent) = match action {
                CardAction::Ban => (AdminLabel::StartBan.text(lang), MemberCardIntent::StartBan),
                CardAction::EditMine
                | CardAction::SendDirect
                | CardAction::Block
                | CardAction::Volume
                | CardAction::Mute
                | CardAction::Voice
                | CardAction::Kick
                | CardAction::Rename
                | CardAction::ClearTagline
                | CardAction::RemoveLink
                | CardAction::RemoveAvatar => return None,
            };
            Some(button(label, intent))
        })
        .collect();
    (kick.is_some() || !buttons.is_empty()).then(|| CardAdminView {
        title: MemberCardLabel::AdminTitle.text(lang).to_owned(),
        kick,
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
        CardStep::Ban => Some(ban_choices(nickname, cancel(), lang)),
        CardStep::ConfirmBan(choice) => Some(ban_confirm(*choice, nickname, cancel(), lang)),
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
