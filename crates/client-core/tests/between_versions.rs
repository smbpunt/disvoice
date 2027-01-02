//! T289: two applications of admins against a real server of another version
//! than theirs (F622, F624). A relay changes what one of them and the server say
//! to each other: an action the server does not know, settings of which the
//! application does not know the value, news that come too late.

#![cfg(feature = "audio")]

mod common;
mod other_version;
#[path = "../../server/tests/raw_common/mod.rs"]
mod raw_common;
mod relay;
mod two_admins;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use common::{app, wait};
use disvoice_client_core::app::{
    AdminTab, AppView, DomainList, Field, Intent, LinkPreviewIntent, ModalView, SettingsPane,
};
use disvoice_client_core::i18n::LanguageChoice;
use disvoice_protocol::{ChannelFormatting, FeatureState, HistoryMode, SettingValue};
use other_version::{NEW, OLD, OtherVersion, too_old_for_it};
use relay::same;
use two_admins::{
    FRIEND, MEMBER, World, adds_server, domains, history_and_formatting, may_mention,
    mention_everyone, menu, previews_off, saved_file_size, set, storage, videos,
};

/// F623: a server too old, then one that finds this application too old: the
/// window that adds it says which side to update, in both languages.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_application_says_which_side_to_update() {
    let sides = [
        (OLD, LanguageChoice::Fr, "demandez à son admin"),
        (OLD, LanguageChoice::En, "ask its admin"),
        (NEW, LanguageChoice::Fr, "mettez l'application à jour"),
        (NEW, LanguageChoice::En, "update the app"),
    ];
    for (version, language, words) in sides {
        let server = OtherVersion::start(version, &[&too_old_for_it()]).await;
        let dir = tempfile::tempdir().unwrap();
        let app = app(dir.path()).await;
        app.send(Intent::SetLanguage(language));
        adds_server(&app, server.address.port(), "alice");
        let says = |view: &AppView| match &view.modal {
            Some(ModalView::AddServer(adding)) => {
                let error = adding.error.as_deref();
                error.is_some_and(|error| error.contains(words))
            }
            _ => false,
        };
        wait(&mut app.views(), words, says).await;
        app.shutdown().await;
    }
}

/// Loses the frames of this type once `lost` says so.
fn losing(
    kind: &'static str,
    lost: &Arc<AtomicBool>,
) -> impl Fn(&str) -> Option<String> + Send + Sync + 'static {
    let lost = Arc::clone(lost);
    let kind = format!("\"type\":\"{kind}\"");
    move |frame| {
        let late = lost.load(Ordering::SeqCst) && frame.contains(&kind);
        (!late).then(|| frame.to_owned())
    }
}

/// F622: an action of this version that the server does not know is refused
/// with words of its own, and the session goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_action_the_server_does_not_know_is_said() {
    let world = World::start().await;
    let renamed =
        |frame: &str| Some(frame.replace("\"set_video_limits\"", "\"set_hologram_limits\""));
    let (alice, relay) = world.alice(same, renamed).await;
    let before = alice.opens(AdminTab::Server, videos).await;
    alice.picks(5, "3");
    let error = |view: &AppView| menu(view)?.error.clone();
    let view = alice
        .sees("the refusal", |view| error(view).is_some())
        .await;
    let said = error(&view).unwrap();
    assert!(
        said.contains("ne connaît pas cette action : il doit être mis à jour"),
        "{said}"
    );
    assert_eq!(videos(&view), Some(before), "nothing changed");
    // Another one goes through the same connection.
    alice.opens(AdminTab::LinkPreviews, domains).await;
    alice.acts_on_previews(LinkPreviewIntent::SetEnabled(FeatureState::Disabled));
    alice
        .sees("previews disabled", |view| previews_off(view) == Some(true))
        .await;
    assert_eq!(relay.connections(), 1, "never cut");
}

/// F624: each admin changes a limit, the second one without the news of the
/// first: both changes stay.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_admins_change_two_limits_of_the_videos() {
    let world = World::start().await;
    let late = Arc::new(AtomicBool::new(true));
    let news = losing("video_limits_changed", &late);
    let (alice, _relay) = world.alice(news, same).await;
    let carol = world.carol().await;
    let before = alice.opens(AdminTab::Server, videos).await;
    carol.opens(AdminTab::Server, videos).await;
    carol.picks(1, "30 images/s");
    let changed = |index: usize| {
        let before = before.clone();
        move |view: &AppView| videos(view).is_some_and(|shown| shown[index] != before[index])
    };
    carol.sees("the frame rate", changed(1)).await;
    assert_eq!(alice.shows(videos).as_ref(), Some(&before), "not told");
    alice.picks(5, "3");
    let view = carol.sees("the webcams", changed(5)).await;
    let mut both = before.clone();
    both[1] = "30 images/s".to_owned();
    both[5] = "3".to_owned();
    assert_eq!(videos(&view), Some(both));
}

/// F624: the same with the storage, whose figures alice read before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_admins_change_two_limits_of_the_storage() {
    let world = World::start().await;
    let (alice, _relay) = world.alice(same, same).await;
    let carol = world.carol().await;
    let before = alice.opens(AdminTab::Storage, storage).await;
    carol.opens(AdminTab::Storage, storage).await;
    carol.types(Field::StorageMaxFile, "25 Mo");
    carol.saves_storage();
    carol
        .sees("the files", |view| saved_file_size(view, "25 Mo"))
        .await;
    assert_eq!(alice.shows(storage), Some(before), "not read again");
    alice.types(Field::StorageMemberQuota, "2 Go");
    alice.saves_storage();
    let both = Some(["25 Mo".to_owned(), "2 Go".to_owned()]);
    alice
        .sees("both, read again", |view| storage(view) == both)
        .await;
}

/// F624: the same with the lists of the link previews and their switch.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_admins_change_the_link_previews() {
    let world = World::start().await;
    let late = Arc::new(AtomicBool::new(false));
    let news = losing("link_preview_settings", &late);
    let (alice, _relay) = world.alice(news, same).await;
    let carol = world.carol().await;
    alice.opens(AdminTab::LinkPreviews, domains).await;
    carol.opens(AdminTab::LinkPreviews, domains).await;
    late.store(true, Ordering::SeqCst);
    carol.types(Field::PreviewAllowedDomain, "un.example");
    carol.acts_on_previews(LinkPreviewIntent::AddDomain(DomainList::Allowed));
    let un = vec!["un.example".to_owned()];
    carol
        .sees("the first", |view| {
            domains(view).is_some_and(|[allowed, _]| allowed == un)
        })
        .await;
    assert_eq!(alice.shows(domains), Some([vec![], vec![]]), "not told");
    alice.types(Field::PreviewBlockedDomain, "deux.example");
    alice.acts_on_previews(LinkPreviewIntent::AddDomain(DomainList::Blocked));
    let both = Some([un.clone(), vec!["deux.example".to_owned()]]);
    carol.sees("both", |view| domains(view) == both).await;
    alice.acts_on_previews(LinkPreviewIntent::SetEnabled(FeatureState::Disabled));
    let view = carol
        .sees("the switch", |view| previews_off(view) == Some(true))
        .await;
    assert_eq!(domains(&view), both, "the lists stay");
}

/// F622, F624: a limit whose value alice does not know, which she reads as the
/// closest one, stays when she changes another.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_limit_read_as_another_is_not_written_back() {
    let world = World::start().await;
    let newer =
        |frame: &str| Some(frame.replace("\"share_frame_rate\":60", "\"share_frame_rate\":45"));
    let (alice, relay) = world.alice(newer, same).await;
    let carol = world.carol().await;
    let shown = alice.opens(AdminTab::Server, videos).await;
    assert_eq!(shown[1], "30 images/s", "the closest under it");
    let before = carol.opens(AdminTab::Server, videos).await;
    alice.picks(5, "3");
    let mut after = before.clone();
    after[5] = "3".to_owned();
    assert_eq!(before[1], "60 images/s");
    carol
        .sees("the webcams alone", |view| {
            videos(view) == Some(after.clone())
        })
        .await;
    assert_eq!(relay.connections(), 1);
}

/// F622, F624: a setting alice reads as unknown stays when she changes the one
/// beside it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_setting_read_as_unknown_stays() {
    let world = World::start().await;
    let carol = world.carol().await;
    carol.opens_settings(SettingsPane::Others).await;
    let history = HistoryMode::Full;
    carol.acts(set(SettingValue::History { history }));
    let shown = |history: &str, formatting: &str| {
        let wanted = Some([history.to_owned(), formatting.to_owned()]);
        move |view: &AppView| history_and_formatting(view) == wanted
    };
    carol
        .sees("the whole history", shown("Complet", "Activée"))
        .await;
    let newer = |frame: &str| Some(frame.replace("\"full\"", "\"since_monday\""));
    let (alice, relay) = world.alice(newer, same).await;
    alice.opens_settings(SettingsPane::Others).await;
    alice
        .sees("unknown", shown("Inconnu de cette version", "Activée"))
        .await;
    // Twice: the history sent along after the first change would show at the
    // second one at the latest.
    for (formatting, label) in [
        (ChannelFormatting::Disabled, "Désactivée"),
        (ChannelFormatting::Enabled, "Activée"),
    ] {
        alice.acts(set(SettingValue::Formatting { formatting }));
        carol
            .sees("the formatting alone", shown("Complet", label))
            .await;
        let view = alice
            .sees("still unknown", shown("Inconnu de cette version", label))
            .await;
        let error = menu(&view).and_then(|menu| menu.error.clone());
        assert_eq!(error, None, "the unknown history was sent along");
    }
    assert_eq!(relay.connections(), 1);
}

/// F622, F624: a role of a kind alice does not know is not among hers; it keeps
/// what it may do when she ticks another one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_role_of_an_unknown_kind_stays_ticked() {
    let world = World::start().await;
    let carol = world.carol().await;
    carol.opens_settings(SettingsPane::Who).await;
    carol.acts(may_mention(MEMBER));
    let allowed = |names: &'static str| {
        move |view: &AppView| mention_everyone(view).as_deref() == Some(names)
    };
    carol.sees("« Membre »", allowed("Membre")).await;
    let member = "\"name\":\"Membre\",\"color\":\"blue\",\"kind\":";
    let newer = move |frame: &str| {
        let custom = format!("{member}\"custom\"");
        Some(frame.replace(&custom, &format!("{member}\"seasonal\"")))
    };
    let (alice, relay) = world.alice(newer, same).await;
    alice.opens_settings(SettingsPane::Who).await;
    alice
        .sees("nobody she knows", |view| {
            mention_everyone(view).is_some_and(|names| !names.contains("Membre"))
        })
        .await;
    alice.acts(may_mention(FRIEND));
    carol.sees("both", allowed("Membre, Ami")).await;
    alice.sees("hers", allowed("Ami")).await;
    assert_eq!(relay.connections(), 1);
}
