use super::*;
use crate::audio::{FakeInput, InputBinding, InputEvent, KeyPosition, MouseButton};
use crate::input::{ShortcutLine, Shortcuts, WatchList};

fn request(button: MouseButton, attempt: u64) -> WatchRequest {
    WatchRequest {
        list: WatchList {
            push_to_talk: Some(InputBinding::Mouse(button)),
            ..WatchList::default()
        },
        attempt,
    }
}

const MIC: ShortcutLine = ShortcutLine::Toggle(ShortcutAction::ToggleMic);

#[test]
fn the_wanted_key_is_watched_then_released() {
    let (back, middle) = (
        request(MouseButton::Back, 0),
        request(MouseButton::Middle, 1),
    );
    let fake = FakeInput::default();
    let mut driver = InputDriver::new(Some(Box::new(fake.clone())));
    assert_eq!(driver.reconcile(None), None);
    assert_eq!(driver.reconcile(Some(&back)), Some(Refusals::new()));
    assert_eq!(fake.watched(), back.list.push_to_talk.clone());
    assert_eq!(driver.reconcile(Some(&back)), None);
    fake.send(InputEvent::Pressed);
    assert_eq!(driver.key().position(), KeyPosition::Down);
    assert_eq!(driver.reconcile(Some(&middle)), Some(Refusals::new()));
    assert_eq!(fake.watched(), middle.list.push_to_talk.clone());
    assert_eq!(driver.key().position(), KeyPosition::Up);
    // Plus rien à suivre, en plein appui : relâchée.
    fake.send(InputEvent::Pressed);
    assert_eq!(driver.reconcile(None), None);
    assert_eq!(fake.watched(), None);
    assert_eq!(driver.key().position(), KeyPosition::Up);
}

/// F103 : sans écoute (système sans implémentation, autorisation
/// refusée), le refus est rapporté une fois par saisie.
#[test]
fn a_refused_watch_is_reported_once_per_attempt() {
    let back = request(MouseButton::Back, 0);
    let unavailable = Some(vec![(ShortcutLine::PushToTalk, InputError::Unavailable)]);
    let mut none = InputDriver::new(None);
    assert_eq!(none.reconcile(Some(&back)), unavailable);
    assert_eq!(none.reconcile(Some(&back)), None);
    assert_eq!(none.reconcile(None), None);
    assert_eq!(none.reconcile(Some(&back)), unavailable);

    let fake = FakeInput::refusing(InputError::PermissionDenied);
    let mut driver = InputDriver::new(Some(Box::new(fake.clone())));
    assert_eq!(
        driver.reconcile(Some(&back)),
        Some(vec![(
            ShortcutLine::PushToTalk,
            InputError::PermissionDenied
        )])
    );
    assert_eq!(driver.reconcile(Some(&back)), None);
    // Autorisation accordée puis même touche saisie de nouveau :
    // l'écoute est retentée et réussit.
    fake.set_refusal(None);
    let again = request(MouseButton::Back, 1);
    assert_eq!(driver.reconcile(Some(&again)), Some(Refusals::new()));
    assert_eq!(fake.watched(), again.list.push_to_talk);
}

/// F145 : la touche de push-to-talk et les raccourcis sont suivis
/// ensemble ; un raccourci tenu ne compte qu'une fois, et un appui en
/// attente est oublié quand l'écoute s'arrête.
#[tokio::test]
async fn shortcuts_are_watched_with_the_key_and_count_once_per_press() {
    let fake = FakeInput::default();
    let mut driver = InputDriver::new(Some(Box::new(fake.clone())));
    let mut both = request(MouseButton::Back, 0);
    both.list.mic = Shortcuts::default().mic;
    assert_eq!(driver.reconcile(Some(&both)), Some(Refusals::new()));
    for _ in 0..3 {
        fake.send_line(MIC, InputEvent::Pressed);
    }
    fake.send(InputEvent::Pressed);
    assert_eq!(driver.key().position(), KeyPosition::Down);
    assert_eq!(driver.next_hit().await, Some(ShortcutAction::ToggleMic));
    assert!(driver.hits.try_recv().is_err(), "un seul appui");
    fake.send_line(MIC, InputEvent::Released);
    fake.send_line(MIC, InputEvent::Pressed);
    assert_eq!(driver.reconcile(None), None);
    assert!(driver.hits.try_recv().is_err(), "appui oublié à l'arrêt");
    assert_eq!(driver.key().position(), KeyPosition::Up);
}
