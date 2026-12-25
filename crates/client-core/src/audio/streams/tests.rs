//! Choice of the length of the calls, without a sound card.

use std::sync::mpsc;

use super::*;
use crate::audio::clock::ManualClock;
use crate::audio::fake_device::{FakeDevices, FakeStream, ShortCalls};
use CallLength::{Short, System};
use ShortCalls::{Broken, FailToOpen, OutOfRange, Taken};
use Way::{Microphone, Speaker};

/// Stream opened: its way, its device and the length of its calls.
type Seen = (Way, String, CallLength);

/// Microphones and speakers "a" and "b" that behave like this with short calls,
/// and what they open.
struct Desk {
    devices: Devices,
    streams: mpsc::Receiver<FakeStream>,
    clock: Arc<dyn Clock>,
}

impl Desk {
    /// `microphones` and `speakers`: behaviour of "a", then of "b".
    fn new(microphones: [ShortCalls; 2], speakers: [ShortCalls; 2]) -> Self {
        let (fake, streams) = FakeDevices::new(&["a", "b"], 48_000, 1);
        let with = |[a, b]: [ShortCalls; 2]| {
            let fake = fake.clone();
            Box::new(fake.with_short_calls("a", a).with_short_calls("b", b))
        };
        Self {
            devices: Devices {
                inputs: with(microphones),
                outputs: with(speakers),
            },
            streams,
            clock: Arc::new(ManualClock::default()),
        }
    }

    fn open(&self, input: &str, output: &str) -> Result<CallLength, AudioError> {
        open(&self.devices, &route(input, output), &self.clock).map(|(_, calls)| calls)
    }

    fn replace(
        &self,
        input: &str,
        output: &str,
        changed: Way,
        current: impl Into<Option<CallLength>>,
    ) -> Result<(Vec<Way>, Option<CallLength>), AudioError> {
        let route = route(input, output);
        let (replaced, calls) =
            replace(&self.devices, &route, changed, current.into(), &self.clock)?;
        let ways = match replaced {
            Replaced::Input(_) => vec![Way::Microphone],
            Replaced::Output(_) => vec![Way::Speaker],
            Replaced::Both(_) => vec![Way::Microphone, Way::Speaker],
        };
        Ok((ways, calls))
    }

    fn seen(&self) -> Vec<Seen> {
        self.streams
            .try_iter()
            .map(|stream| match stream {
                FakeStream::Input { device, calls, .. } => (Way::Microphone, device, calls),
                FakeStream::Output { device, calls, .. } => (Way::Speaker, device, calls),
            })
            .collect()
    }
}

fn route(input: &str, output: &str) -> Route {
    let device = |name| DeviceChoice::Device(format!("fake:{name}"));
    Route {
        input: device(input),
        output: device(output),
    }
}

fn microphone(name: &str, calls: CallLength) -> Seen {
    (Way::Microphone, name.to_owned(), calls)
}

fn speaker(name: &str, calls: CallLength) -> Seen {
    (Way::Speaker, name.to_owned(), calls)
}

const ALL_TAKEN: [ShortCalls; 2] = [Taken, Taken];

#[test]
fn both_ways_get_short_calls_when_both_devices_take_them() {
    let desk = Desk::new(ALL_TAKEN, ALL_TAKEN);
    assert_eq!(desk.open("a", "b").ok(), Some(Short));
    assert_eq!(desk.seen(), [microphone("a", Short), speaker("b", Short)]);
}

/// Known from the announced range: nothing is opened for nothing.
#[test]
fn neither_way_gets_short_calls_when_one_device_does_not_announce_them() {
    for (microphones, speakers) in [
        ([OutOfRange, Taken], ALL_TAKEN),
        (ALL_TAKEN, [OutOfRange, Taken]),
    ] {
        let desk = Desk::new(microphones, speakers);
        assert_eq!(desk.open("a", "a").ok(), Some(System));
        assert_eq!(desk.seen(), [microphone("a", System), speaker("a", System)]);
    }
}

#[test]
fn both_ways_go_back_to_the_system_setting_when_one_fails_to_open() {
    for (microphones, speakers) in [
        ([FailToOpen, Taken], ALL_TAKEN),
        (ALL_TAKEN, [FailToOpen, Taken]),
    ] {
        let desk = Desk::new(microphones, speakers);
        assert_eq!(desk.open("a", "a").ok(), Some(System));
        let seen = desk.seen();
        assert!(seen.ends_with(&[microphone("a", System), speaker("a", System)]));
    }
}

#[test]
fn a_device_that_never_opens_is_an_error() {
    let desk = Desk::new([Broken, Taken], ALL_TAKEN);
    assert!(desk.open("a", "a").is_err());
    assert!(matches!(
        desk.open("absent", "a"),
        Err(AudioError::UnknownDevice(_))
    ));
}

#[test]
fn a_change_that_keeps_the_length_only_opens_the_new_device() {
    let desk = Desk::new(ALL_TAKEN, ALL_TAKEN);
    let changed = desk.replace("b", "a", Microphone, Short);
    assert_eq!(changed.ok(), Some((vec![Microphone], Some(Short))));
    assert_eq!(desk.seen(), [microphone("b", Short)]);
    let changed = desk.replace("b", "b", Speaker, Short);
    assert_eq!(changed.ok(), Some((vec![Speaker], Some(Short))));
    assert_eq!(desk.seen(), [speaker("b", Short)]);

    let refusing = Desk::new([OutOfRange, OutOfRange], ALL_TAKEN);
    let changed = refusing.replace("b", "a", Microphone, System);
    assert_eq!(changed.ok(), Some((vec![Microphone], Some(System))));
    assert_eq!(refusing.seen(), [microphone("b", System)]);
}

/// Towards a device without short calls, then back.
#[test]
fn both_ways_follow_a_device_that_changes_the_length() {
    let both = || vec![Microphone, Speaker];
    let desk = Desk::new(ALL_TAKEN, [Taken, OutOfRange]);
    let changed = desk.replace("a", "b", Speaker, Short);
    assert_eq!(changed.ok(), Some((both(), Some(System))));
    assert_eq!(desk.seen(), [speaker("b", System), microphone("a", System)]);
    let changed = desk.replace("a", "a", Speaker, System);
    assert_eq!(changed.ok(), Some((both(), Some(Short))));
    assert_eq!(desk.seen(), [speaker("a", Short), microphone("a", Short)]);
}

#[test]
fn both_ways_go_back_to_the_system_setting_when_the_new_device_fails_to_open() {
    for current in [Short, System] {
        let desk = Desk::new([Taken, FailToOpen], ALL_TAKEN);
        let changed = desk.replace("b", "a", Microphone, current);
        assert_eq!(
            changed.ok(),
            Some((vec![Microphone, Speaker], Some(System)))
        );
        assert_eq!(desk.seen(), [microphone("b", System), speaker("a", System)]);
    }
}

/// The device in use is not even touched: it keeps the length it has.
#[test]
fn a_new_device_that_never_opens_leaves_the_other_way_alone() {
    let desk = Desk::new(ALL_TAKEN, [Taken, Broken]);
    for current in [Short, System] {
        assert!(desk.replace("a", "b", Speaker, current).is_err());
        assert!(desk.replace("a", "absent", Speaker, current).is_err());
        assert_eq!(desk.seen(), []);
    }
}

/// The microphone in use was unplugged: the speaker can still be changed, and
/// both ways get the same length again with the next microphone.
#[test]
fn an_absent_device_does_not_prevent_the_change_of_the_other() {
    let desk = Desk::new(ALL_TAKEN, [Taken, OutOfRange]);
    for output in ["a", "b"] {
        let changed = desk.replace("absent", output, Speaker, Short);
        assert_eq!(changed.ok(), Some((vec![Speaker], None)));
    }
    desk.seen();
    for (output, calls) in [("a", Short), ("b", System)] {
        let changed = desk.replace("b", output, Microphone, None);
        assert_eq!(changed.ok(), Some((vec![Microphone, Speaker], Some(calls))));
        assert_eq!(
            desk.seen(),
            [microphone("b", calls), speaker(output, calls)]
        );
    }
    // Nothing to realign when the speaker already had the system setting.
    let changed = desk.replace("absent", "a", Speaker, System);
    assert_eq!(changed.ok(), Some((vec![Speaker], Some(System))));
}
