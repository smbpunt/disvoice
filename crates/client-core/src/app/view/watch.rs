//! "Watch" and what follows, in the call view (F530 to F538): the buttons, the
//! sentence beside them, the place of the player, the agreement and its line
//! in the settings.

use disvoice_protocol::ChannelId;

use super::super::intent::{Intent, PlaybackIntent};
use super::super::interface_prefs::YoutubeAgreement;
use super::super::model::AppModel;
use super::super::model::playback::{Component, video_of};
use super::super::outside::OutsidePage;
use super::super::states::ServerStates;
use super::super::video_plan::PlayerHidden;
use super::{PlayerStatus, playback};
use crate::i18n::{CommonLabel, Lang, WatchLabel};
use crate::servers::ServerId;

/// The video of the channel, for me alone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchView {
    /// "Watch", "Join again", "Synchronize again" or "Try again".
    pub main: Option<WatchActionView>,
    /// "Stop watching".
    pub stop: Option<WatchActionView>,
    /// What to know now: a piece of advice, or why nothing is seen.
    pub note: Option<String>,
    /// Help for a component that is missing or does not start (F538).
    pub help: Option<PageLinkView>,
    /// The player has a place in the call view, with this text under it: it is
    /// read as long as the player is not there. `None`: no place.
    pub place: Option<String>,
}

/// Button of the player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchActionView {
    /// Its label.
    pub label: String,
    /// What it does; `None`: greyed, [`WatchView::note`] says why.
    pub intent: Option<Intent>,
}

/// Link to a page of [`OutsidePage`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageLinkView {
    /// Its label.
    pub label: String,
    /// Where it goes.
    pub page: OutsidePage,
}

/// The agreement, before anything is loaded (F531).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchAgreementView {
    /// Question.
    pub title: String,
    /// What it means, a sentence each.
    pub sentences: Vec<String>,
    /// Our page, the terms of YouTube, the policy of Google.
    pub links: Vec<PageLinkView>,
    /// Yes: kept, and the video opens.
    pub agree: WatchActionView,
    /// "Cancel": nothing is loaded.
    pub decline: WatchActionView,
}

/// The agreement in the settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchSettingsView {
    /// "YouTube videos".
    pub title: String,
    /// Is it given?
    pub state: String,
    /// Takes it back; `None` if it is not given.
    pub withdraw: Option<WatchActionView>,
    /// Our page.
    pub privacy: PageLinkView,
}

fn action(label: WatchLabel, does: PlaybackIntent, lang: Lang) -> WatchActionView {
    WatchActionView {
        label: label.text(lang).to_owned(),
        intent: Some(Intent::Playback(does)),
    }
}

fn page(label: WatchLabel, page: OutsidePage, lang: Lang) -> PageLinkView {
    PageLinkView {
        label: label.text(lang).to_owned(),
        page,
    }
}

/// For the voice channel of the call view; nothing without a video.
pub(super) fn view(
    model: &AppModel,
    states: &dyn ServerStates,
    channel: (ServerId, ChannelId),
) -> Option<WatchView> {
    video_of(channel, states)?;
    let lang = model.lang();
    Some(match playback::status(model, states) {
        None | Some(PlayerStatus::AwaitsAgreement) => offer(model, states, channel),
        Some(status) => watched(status, lang),
    })
}

/// "Watch", and why it is greyed.
fn offer(model: &AppModel, states: &dyn ServerStates, channel: (ServerId, ChannelId)) -> WatchView {
    let lang = model.lang();
    let missing = match model.playback.component {
        Component::Usable | Component::Faltering => None,
        Component::Missing => Some(WatchLabel::ComponentMissing),
        Component::NotStarting => Some(WatchLabel::ComponentNotStarting),
    };
    let linked = model.voice_place(states) == Some(channel);
    let greyed = missing.or((!linked).then_some(WatchLabel::JoinFirst));
    let mut main = action(WatchLabel::Watch, PlaybackIntent::Watch, lang);
    main.intent.take_if(|_| greyed.is_some());
    let help = page(WatchLabel::ComponentHelp, OutsidePage::WebComponent, lang);
    WatchView {
        main: Some(main),
        stop: None,
        note: Some(note(greyed.unwrap_or(WatchLabel::HeadsetAdvised), lang)),
        help: missing.map(|_| help),
        place: None,
    }
}

fn note(label: WatchLabel, lang: Lang) -> String {
    label.text(lang).to_owned()
}

/// "Watch" was clicked: what is there, and what to do.
fn watched(status: PlayerStatus, lang: Lang) -> WatchView {
    let (said, main) = match status {
        PlayerStatus::Hidden(PlayerHidden::NoRoom) => (Some(WatchLabel::NoRoom), None),
        // Its place is known at the next draw.
        PlayerStatus::Hidden(PlayerHidden::NotLaid)
        | PlayerStatus::Loading
        | PlayerStatus::AwaitsAgreement => (Some(WatchLabel::Loading), None),
        PlayerStatus::Hidden(
            PlayerHidden::Overlay
            | PlayerHidden::WindowReduced
            | PlayerHidden::BehindFullscreen
            | PlayerHidden::CallNotShown,
        ) => (Some(WatchLabel::Covered), None),
        PlayerStatus::NeedsClick => (Some(WatchLabel::NeedsClick), None),
        PlayerStatus::Playing => (None, None),
        PlayerStatus::Alone => (
            Some(WatchLabel::Alone),
            Some((WatchLabel::Rejoin, PlaybackIntent::Rejoin)),
        ),
        PlayerStatus::Behind => (
            Some(WatchLabel::Behind),
            Some((WatchLabel::Resynchronize, PlaybackIntent::Resynchronize)),
        ),
        PlayerStatus::Refused => (Some(WatchLabel::Refused), None),
        PlayerStatus::Broken => (
            Some(WatchLabel::Broken),
            Some((WatchLabel::Retry, PlaybackIntent::Watch)),
        ),
    };
    // Nothing to show there: the others take the room.
    let over = matches!(status, PlayerStatus::Refused | PlayerStatus::Broken);
    let said = said.map(|label| note(label, lang));
    WatchView {
        main: main.map(|(label, does)| action(label, does, lang)),
        stop: Some(action(WatchLabel::Stop, PlaybackIntent::Stop, lang)),
        place: (!over).then(|| said.clone().unwrap_or_default()),
        note: said.or_else(|| Some(note(WatchLabel::HeadsetAdvised, lang))),
        help: None,
    }
}

/// The agreement (F531), while it is asked for.
pub(super) fn agreement(model: &AppModel) -> Option<WatchAgreementView> {
    model.playback.asked?;
    let lang = model.lang();
    let sentences = [
        WatchLabel::AgreementAddress,
        WatchLabel::AgreementCookies,
        WatchLabel::AgreementKept,
    ];
    Some(WatchAgreementView {
        title: WatchLabel::AgreementTitle.text(lang).to_owned(),
        sentences: sentences.map(|label| note(label, lang)).into(),
        links: vec![
            page(WatchLabel::PrivacyPage, OutsidePage::Privacy, lang),
            page(WatchLabel::YoutubeTerms, OutsidePage::YoutubeTerms, lang),
            page(WatchLabel::GooglePrivacy, OutsidePage::GooglePrivacy, lang),
        ],
        agree: action(WatchLabel::Agree, PlaybackIntent::Agree, lang),
        decline: WatchActionView {
            label: CommonLabel::Cancel.text(lang).to_owned(),
            intent: Some(Intent::Playback(PlaybackIntent::Decline)),
        },
    })
}

/// Its line in the settings.
pub(super) fn settings(model: &AppModel) -> WatchSettingsView {
    let lang = model.lang();
    let (state, given) = match model.interface.youtube {
        YoutubeAgreement::Given => (WatchLabel::SettingsGiven, true),
        YoutubeAgreement::NotGiven => (WatchLabel::SettingsNotGiven, false),
    };
    let withdraw = action(
        WatchLabel::Withdraw,
        PlaybackIntent::WithdrawAgreement,
        lang,
    );
    WatchSettingsView {
        title: WatchLabel::SettingsTitle.text(lang).to_owned(),
        state: note(state, lang),
        withdraw: given.then_some(withdraw),
        privacy: page(WatchLabel::PrivacyPage, OutsidePage::Privacy, lang),
    }
}
