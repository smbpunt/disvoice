//! "Watch" as the call view shows it: the agreement (F531), the component that
//! is missing or does not start (F538), and what is said beside the player.

use super::super::DISCUSSION;
use super::super::alerts::JEUX;
use super::*;
use crate::app::outside::OutsidePage;
use crate::app::overlay::Overlay;
use crate::app::video_plan::PlayerHidden;
use crate::app::view::{AppView, CenterView, MainView, ModalView, WatchAgreementView, WatchView};
use crate::player::{PlayerError, PlayerFault};

/// What the call view on screen says of the video.
pub(super) fn watch_of(view: &AppView) -> Option<WatchView> {
    let MainView::Server(server) = &view.main else {
        return None;
    };
    match &server.center {
        CenterView::Call(call) => call.watch.clone(),
        CenterView::Chat(_) | CenterView::NoChannel => None,
    }
}

fn shown(rig: &Rig) -> WatchView {
    watch_of(&rig.harness.view()).expect("a video in the call view")
}

fn agreement(rig: &Rig) -> Option<WatchAgreementView> {
    match rig.harness.view().modal {
        Some(ModalView::WatchAgreement(view)) => Some(view),
        Some(other) => panic!("another window: {other:?}"),
        None => None,
    }
}

fn click(rig: &mut Rig, intent: Option<Intent>) {
    rig.intent(intent.expect("active"));
}

fn click_watch(rig: &mut Rig) {
    let main = shown(rig).main.expect("a button");
    assert_eq!(main.label, "Regarder");
    click(rig, main.intent);
}

/// Bob's video plays, nothing agreed to.
fn offered() -> Rig {
    let mut rig = Rig::new(Role::Member);
    rig.play(7);
    rig
}

/// F531: "Au premier « Regarder » sur un poste, une fenêtre dit que YouTube
/// verra l'adresse IP et peut déposer des cookies, avec les liens vers notre
/// page de confidentialité, les conditions de YouTube et la politique de
/// Google."
#[test]
fn the_first_watch_says_what_youtube_learns() {
    let mut rig = offered();
    assert_eq!(agreement(&rig), None, "asked at the click only");
    click_watch(&mut rig);
    let asked = agreement(&rig).expect("the window");
    let said = asked.sentences.join(" ");
    assert!(said.contains("YouTube verra votre adresse IP"), "{said}");
    assert!(said.contains("peut déposer des cookies"), "{said}");
    assert!(said.contains("réglages, onglet Apparence"), "{said}");
    let pages: Vec<_> = asked.links.iter().map(|link| link.page).collect();
    assert_eq!(
        pages,
        [
            OutsidePage::Privacy,
            OutsidePage::YoutubeTerms,
            OutsidePage::GooglePrivacy
        ]
    );
    let addresses = pages.iter().map(|page| page.address());
    assert_eq!(
        addresses.collect::<Vec<_>>(),
        [
            "https://github.com/smbpunt/disvoice/blob/main/docs/CONFIDENTIALITE.md",
            "https://www.youtube.com/t/terms",
            "https://policies.google.com/privacy",
        ]
    );
    // Over the call: whatever opens there takes the player off.
    assert!(rig.harness.view().covered());
}

/// F531: "Sans accord, rien n'est chargé", whichever way it is refused; and it
/// is asked again the next time.
#[test]
fn every_way_out_of_the_agreement_loads_nothing() {
    let decline = Intent::Playback(PlaybackIntent::Decline);
    for refusal in [decline, Intent::Cancel, Intent::DismissOutside] {
        let mut rig = offered();
        click_watch(&mut rig);
        let asked = agreement(&rig).expect("the window");
        assert_eq!(asked.decline.label, "Annuler");
        rig.intent(refusal.clone());
        rig.run(5);
        assert_eq!(agreement(&rig), None, "{refusal:?}");
        assert_eq!((rig.host.opened(), rig.sent.len()), (0, 0), "{refusal:?}");
        let kept = rig.harness.model.interface.youtube;
        assert_eq!(kept, YoutubeAgreement::NotGiven, "{refusal:?}");
        click_watch(&mut rig);
        assert!(agreement(&rig).is_some(), "asked again after {refusal:?}");
    }
}

/// F531: under the question, nothing else is done: a click meant for what was
/// there a moment ago does not agree, nor leaves the question open behind it.
/// F533: it is a window like the others for the rule.
#[test]
fn the_agreement_takes_the_clicks() {
    let mut rig = offered();
    click_watch(&mut rig);
    let over = Overlay::first_over_the_call(&rig.harness.model);
    assert_eq!(over, Some(Overlay::Window));
    rig.intent(Intent::OpenSettings);
    rig.intent(Intent::SelectChannel(channel(DISCUSSION)));
    assert!(agreement(&rig).is_some());
    assert_eq!(rig.host.opened(), 0);
}

/// F531: agreed to, the video opens; "L'accord est gardé": the next video and
/// the next launch do not ask.
#[test]
fn an_agreement_is_asked_once() {
    let mut rig = offered();
    click_watch(&mut rig);
    let asked = agreement(&rig).expect("the window");
    assert_eq!(asked.agree.label, "Accepter et regarder");
    click(&mut rig, asked.agree.intent);
    assert_eq!((agreement(&rig), rig.host.open_now()), (None, 1));
    rig.changed(None);

    let mut later = offered();
    later.harness.model.interface = rig.harness.model.interface.clone();
    click_watch(&mut later);
    assert_eq!((agreement(&later), later.host.open_now()), (None, 1));
}

/// F531: the question goes with its video, or with the channel.
#[test]
fn the_question_goes_with_the_video() {
    let mut rig = offered();
    click_watch(&mut rig);
    rig.changed(None);
    assert_eq!(agreement(&rig), None);

    let mut rig = offered();
    click_watch(&mut rig);
    rig.harness.states.voice = Some((A, channel(JEUX)));
    rig.message(ServerMessage::VoiceMoved {
        channel_id: channel(JEUX),
    });
    assert_eq!(agreement(&rig), None);
    assert_eq!(rig.host.opened(), 0);
}

/// F531: "se retire dans les réglages": said there, and taken back there, the
/// player closing at once; nothing to take back before.
#[test]
fn the_settings_say_the_agreement_and_take_it_back() {
    let mut rig = Rig::watching(Role::Member);
    rig.intent(Intent::OpenSettings);
    let tab = crate::app::SettingsTab::Appearance;
    rig.intent(Intent::ShowSettingsTab(tab));
    let settings = |rig: &Rig| match rig.harness.view().modal {
        Some(ModalView::Settings(settings)) => match *settings {
            crate::app::SettingsView::Appearance(view) => view.watch.clone(),
            other => panic!("another tab: {other:?}"),
        },
        other => panic!("no settings: {other:?}"),
    };
    let before = settings(&rig);
    assert!(before.state.starts_with("Vous avez accepté"));
    assert_eq!(before.privacy.page, OutsidePage::Privacy);
    let withdraw = before.withdraw.expect("to take back");
    assert_eq!(withdraw.label, "Retirer mon accord");
    let commands = rig.harness.intent(withdraw.intent.expect("active"));
    let kept = commands.iter().find_map(|command| match command {
        Command::SaveInterface(prefs) => Some(prefs.youtube),
        _ => None,
    });
    assert_eq!(kept, Some(YoutubeAgreement::NotGiven));
    rig.carry_out(commands);
    assert_eq!(rig.host.open_now(), 0);
    let after = settings(&rig);
    assert!(after.state.contains("au premier « Regarder »"));
    assert_eq!(after.withdraw, None);
}

/// F530, F534: what is said, and the buttons, at each step.
#[test]
fn each_step_says_what_to_do() {
    let mut rig = offered();
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    let advice = "Casque conseillé : sans lui, votre micro peut renvoyer le son de la vidéo.";
    let before = shown(&rig);
    assert_eq!(
        (before.note.as_deref(), before.advice.as_deref()),
        (None, Some(advice))
    );
    assert_eq!((before.stop, before.place), (None, None));

    let step = |rig: &Rig| {
        let view = shown(rig);
        let main = view.main.map(|main| main.label);
        let stop = view.stop.expect("always there");
        assert_eq!(stop.intent, Some(Intent::Playback(PlaybackIntent::Stop)));
        assert_eq!(stop.label, "Ne plus regarder");
        (main, view.note.unwrap_or_default(), view.place)
    };
    let place = |text: &str| Some(text.to_owned());
    let label = |text: &str| Some(text.to_owned());
    // The place is drawn before the player opens: it must be known.
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Main,
        PlayerRoom::Unknown,
    ));
    click_watch(&mut rig);
    assert_eq!(rig.host.opened(), 0);
    let loading = (None, "Chargement…".to_owned(), place("Chargement…"));
    assert_eq!(step(&rig), loading);
    rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough));
    assert_eq!((rig.host.opened(), step(&rig)), (1, loading));
    rig.page_says(PlayerEvent::NeedsClick);
    assert!(step(&rig).1.starts_with("Cliquez dans la vidéo"));
    rig.ready();
    rig.run(8);
    // D5: nothing is said while it plays, not even the advice.
    assert_eq!(step(&rig), (None, String::new(), place("")));
    assert_eq!(shown(&rig).advice, None);
    rig.playing = false;
    rig.run(2);
    let (main, note, _) = step(&rig);
    assert_eq!(main, label("Rejoindre"));
    assert_eq!(note, "En pause chez vous seulement.");
    let rejoin = shown(&rig).main.and_then(|main| main.intent);
    click(&mut rig, rejoin);
    rig.run(3);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));

    // F532: said, and its place kept to see when there is room again.
    rig.act(PlaybackIntent::Room(
        PlayerWindow::Main,
        PlayerRoom::TooSmall,
    ));
    let (_, note, laid) = step(&rig);
    assert!(note.contains("agrandissez la fenêtre"), "{note}");
    assert!(laid.is_some());
    rig.act(PlaybackIntent::Room(PlayerWindow::Main, PlayerRoom::Enough));

    rig.page_says(PlayerEvent::Failed(PlayerFault::Broken));
    let (main, note, laid) = step(&rig);
    assert_eq!((main, laid), (label("Réessayer"), None));
    assert!(note.contains("Les autres la voient toujours"), "{note}");
    let retry = shown(&rig).main.and_then(|main| main.intent);
    click(&mut rig, retry);
    assert_eq!(rig.host.open_now(), 1);
    rig.page_says(PlayerEvent::Failed(PlayerFault::Refused));
    let (main, note, laid) = step(&rig);
    assert_eq!((main, laid), (None, None));
    assert!(note.starts_with("YouTube ne permet pas"), "{note}");
}

/// F534: three jumps did not bring it back.
#[test]
fn a_player_that_gave_up_can_be_synchronized_again() {
    let mut rig = Rig::watching(Role::Member);
    // Each jump lands five seconds late.
    let mut jumps = usize::MAX;
    for _ in 0..30 {
        let seek = |call: &&FakeCall| matches!(call, FakeCall::Ordered(PlayerOrder::Seek(_)));
        let made = rig.calls.iter().filter(seek).count();
        if made != jumps {
            rig.position -= Duration::from_secs(5);
            jumps = made;
        }
        rig.run(1);
    }
    assert_eq!(rig.status(), Some(PlayerStatus::Behind));
    let view = shown(&rig);
    assert!(view.note.unwrap().contains("suivre les autres"));
    let main = view.main.expect("a button");
    assert_eq!(main.label, "Resynchroniser");
    click(&mut rig, main.intent);
    rig.run(4);
    assert_eq!(rig.status(), Some(PlayerStatus::Playing));
}

/// Music is not watched, and offers nothing.
#[test]
fn music_offers_no_watch() {
    let mut rig = Rig::new(Role::Member);
    assert_eq!(watch_of(&rig.harness.view()), None);
    let music = item(9, PlaybackMedia::Music, BOB);
    rig.changed(Some(current(music, PlaybackState::Playing, 0)));
    assert_eq!(watch_of(&rig.harness.view()), None);
}

/// F538: missing or refusing to start at launch: greyed, with the reason and a
/// link; a click that comes anyway neither asks nor opens anything.
#[test]
fn without_the_component_watch_is_greyed_with_the_reason() {
    for (support, said) in [
        (PlayerError::Missing, "Il manque le composant web"),
        (
            PlayerError::Failed("version 90 is too old".into()),
            "Le composant web du système ne démarre pas",
        ),
    ] {
        for youtube in [YoutubeAgreement::NotGiven, YoutubeAgreement::Given] {
            let mut rig = Rig::new(Role::Member);
            rig.harness.model.set_player_support(Err(support.clone()));
            rig.harness.model.interface.youtube = youtube;
            rig.play(7);
            let view = shown(&rig);
            let main = view.main.expect("still drawn");
            assert_eq!((main.label.as_str(), main.intent), ("Regarder", None));
            assert!(view.note.unwrap().starts_with(said));
            let help = view.help.expect("a link");
            assert_eq!(help.page, OutsidePage::WebComponent);
            rig.act(PlaybackIntent::Watch);
            rig.run(3);
            assert_eq!((rig.host.opened(), rig.status()), (0, None));
            assert_eq!(agreement(&rig), None);
        }
    }
    let mut rig = offered();
    rig.harness.model.set_player_support(Ok(()));
    assert_eq!(shown(&rig).help, None);
    click_watch(&mut rig);
}

/// F538: it was there at launch and does not start: offered once more, it may
/// only have been slow, then greyed too, the choice to watch over, and the next
/// video does not try again.
#[test]
fn a_component_that_does_not_start_greys_watch() {
    let mut rig = offered();
    rig.harness.model.interface.youtube = YoutubeAgreement::Given;
    rig.host = FakeHost::refusing(PlayerError::Failed("no web view".into()));
    let sink = Rc::clone(&rig.said);
    let events: SeatEvents = Rc::new(move |id, event| sink.borrow_mut().push((id, event)));
    rig.seat = PlayerSeat::new(rig.host.clone(), events);
    click_watch(&mut rig);
    assert_eq!(rig.status(), Some(PlayerStatus::Broken));
    let again = shown(&rig).main.expect("a button");
    assert_eq!(again.label, "Réessayer");
    click(&mut rig, again.intent);
    let greyed = |rig: &Rig| {
        let view = shown(rig);
        let note = view.note.unwrap_or_default();
        assert!(note.contains("ne démarre pas"), "{note}");
        assert_eq!(
            view.help.map(|help| help.page),
            Some(OutsidePage::WebComponent)
        );
        assert_eq!(view.main.and_then(|main| main.intent), None);
    };
    greyed(&rig);
    assert_eq!((rig.status(), rig.sent.len()), (None, 0));
    rig.play(8);
    greyed(&rig);
    // The rest of the call is untouched.
    assert!(rig.harness.view().call.is_some());
}

/// F538: a start that worked wipes the slate: two slow ones apart grey nothing.
#[test]
fn a_component_that_started_is_trusted_again() {
    let mut rig = Rig::watching(Role::Member);
    for _ in 0..2 {
        rig.page_says(PlayerEvent::Failed(PlayerFault::NotStarted));
        assert_eq!(rig.status(), Some(PlayerStatus::Broken));
        let again = shown(&rig).main.and_then(|main| main.intent);
        click(&mut rig, again);
        rig.ready();
    }
    assert_eq!(rig.host.open_now(), 1);
}

/// The voice link comes a moment after the channel: "Watch" waits for it.
#[test]
fn watch_waits_for_the_voice_link() {
    let mut rig = offered();
    let link = crate::servers::VoiceStatus::Joining(channel(SALON));
    rig.event(ServerEventKind::Voice(link));
    let view = shown(&rig);
    assert_eq!(view.main.and_then(|main| main.intent), None);
    assert!(view.note.unwrap().contains("liaison vocale"));
    assert_eq!(view.help, None);
}

/// F533: under a menu, the place stays and says why it is empty.
#[test]
fn a_covered_place_says_why() {
    let mut rig = Rig::watching(Role::Member);
    rig.harness.model.share.menu = true;
    rig.settle();
    let hidden = PlayerStatus::Hidden(PlayerHidden::Overlay);
    assert_eq!(rig.status(), Some(hidden));
    let place = shown(&rig).place.expect("still laid");
    assert!(place.starts_with("En pause chez vous"), "{place}");
}
