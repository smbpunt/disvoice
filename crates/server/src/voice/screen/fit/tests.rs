//! Order of the steps down and up, delays, and links at the edge of a step
//! (F487).

use disvoice_protocol::UserId;

use super::*;

const FULL: Option<VideoVersion> = Some(VideoVersion::Full);
const LIGHT: Option<VideoVersion> = Some(VideoVersion::Light);

fn share(id: u64) -> VideoId {
    VideoId::share(UserId::new(id).unwrap())
}

fn webcam(id: u64) -> VideoId {
    VideoId::webcam(UserId::new(id).unwrap())
}

fn measured(kbps: u32) -> Weight {
    Weight {
        measured: Some(kbps),
        usual: 9_999,
    }
}

/// Full view: 4,000 and 800 kbit/s and the sound for a share, 1,500 and 300
/// for a webcam.
fn ask(video: VideoId) -> Ask {
    let (full, light, sound) = match video.kind {
        VideoKind::Share => (4_000, 800, true),
        VideoKind::Webcam => (1_500, 300, false),
    };
    Ask {
        video,
        asked: Served {
            version: FULL,
            sound,
        },
        has_sound: sound,
        full: measured(full),
        light: measured(light),
    }
}

/// Webcam 1, share 2, webcam 3, share 4: in the order they were turned on.
fn four() -> Vec<Ask> {
    [webcam(1), share(2), webcam(3), share(4)].map(ask).to_vec()
}

fn served(fit: &Fit, asks: &[Ask]) -> Vec<(Option<VideoVersion>, bool)> {
    let served = asks.iter().map(|ask| fit.served(ask));
    served
        .map(|served| (served.version, served.sound))
        .collect()
}

/// Estimate that just fits this load.
fn enough_for(kbps: u32) -> u32 {
    kbps.div_ceil(MARGIN_PERCENT) * 100
}

/// Looks at this estimate every 250 ms during `seconds`, from `start`.
fn hold(fit: &mut Fit, asks: &[Ask], kbps: u32, start: Instant, seconds: u32) -> Instant {
    let end = start + Duration::from_secs(1) * seconds;
    let mut now = start;
    while now < end {
        fit.follow_link(asks, kbps, now);
        now += Duration::from_millis(250);
    }
    end
}

/// What is served at each step of the ladder of `four`, and its load.
type Rung = ([(Option<VideoVersion>, bool); 4], u32);

const RUNGS: [Rung; 11] = [
    (
        [(FULL, false), (FULL, true), (FULL, false), (FULL, true)],
        11_300,
    ),
    (
        [(FULL, false), (FULL, true), (LIGHT, false), (FULL, true)],
        10_100,
    ),
    (
        [(LIGHT, false), (FULL, true), (LIGHT, false), (FULL, true)],
        8_900,
    ),
    (
        [(LIGHT, false), (FULL, true), (LIGHT, false), (LIGHT, true)],
        5_700,
    ),
    (
        [(LIGHT, false), (LIGHT, true), (LIGHT, false), (LIGHT, true)],
        2_500,
    ),
    (
        [(LIGHT, false), (LIGHT, true), (None, false), (LIGHT, true)],
        2_200,
    ),
    (
        [(None, false), (LIGHT, true), (None, false), (LIGHT, true)],
        1_900,
    ),
    (
        [(None, false), (LIGHT, true), (None, false), (None, true)],
        1_100,
    ),
    (
        [(None, false), (None, true), (None, false), (None, true)],
        300,
    ),
    (
        [(None, false), (None, true), (None, false), (None, false)],
        150,
    ),
    (
        [(None, false), (None, false), (None, false), (None, false)],
        0,
    ),
];

/// F487: the webcams go light, then the shares, then the webcams are cut, each
/// time the last one turned on first; the sound of the shares goes last.
/// Everything comes back up in the reverse order.
#[test]
fn everything_goes_down_in_order_and_comes_back_in_reverse() {
    let asks = four();
    let mut fit = Fit::default();
    let mut now = Instant::now();
    fit.follow_views(&asks, None);
    assert_eq!(served(&fit, &asks), RUNGS[0].0);
    for (views, load) in RUNGS {
        now = hold(&mut fit, &asks, enough_for(load), now, 1);
        assert_eq!(served(&fit, &asks), views, "down to {load}");
    }
    for (views, load) in RUNGS.into_iter().rev() {
        now = hold(&mut fit, &asks, enough_for(load), now, 5);
        assert_eq!(served(&fit, &asks), views, "up to {load}");
    }
}

/// A short drop of the estimate lowers nothing, and a rise waits for its
/// delay; a fall goes straight to the step that fits.
#[test]
fn a_step_waits_for_its_delay() {
    let asks = four();
    let mut fit = Fit::default();
    let start = Instant::now();
    let at = |millis| start + Duration::from_millis(millis);
    fit.follow_link(&asks, 1_000, at(0));
    fit.follow_link(&asks, 1_000, at(499));
    assert_eq!(fit.taken, 0);
    fit.follow_link(&asks, 20_000, at(500));
    fit.follow_link(&asks, 1_000, at(600));
    assert_eq!(fit.taken, 0, "the delay starts again");
    fit.follow_link(&asks, 1_000, at(1_100));
    assert_eq!(served(&fit, &asks), RUNGS[8].0);

    fit.follow_link(&asks, 20_000, at(2_000));
    fit.follow_link(&asks, 1_000, at(3_000));
    fit.follow_link(&asks, 20_000, at(3_500));
    fit.follow_link(&asks, 20_000, at(7_499));
    assert_eq!(fit.taken, 8);
    fit.follow_link(&asks, 20_000, at(7_500));
    assert_eq!(fit.taken, 0);
}

/// Changes of what is served over ten minutes of this estimate, looked at every
/// 250 ms.
fn changes(estimate: impl Fn(u64, usize) -> u32) -> usize {
    let asks = [ask(share(1))];
    let mut fit = Fit::default();
    let start = Instant::now();
    let mut changes = 0;
    for tick in 0..2_400 {
        let before = fit.taken;
        let now = start + Duration::from_millis(250 * tick);
        fit.follow_link(&asks, estimate(tick, before), now);
        changes += usize::from(fit.taken != before);
    }
    changes
}

/// F487: no back and forth. An estimate that wavers around a step, fast or
/// slowly, or a link that only holds the light version but lets hope for more
/// each time the full one stops, changes what is served less and less often.
#[test]
fn a_link_at_the_edge_of_a_step_does_not_go_back_and_forth() {
    // The full version and its sound need 4,611 kbit/s.
    let fast = |tick: u64, _| if tick.is_multiple_of(2) { 4_300 } else { 5_000 };
    assert!(changes(fast) <= 1);
    let slow = |tick: u64, _| {
        if (tick / 24).is_multiple_of(2) {
            4_300
        } else {
            5_000
        }
    };
    let slowly = changes(slow);
    assert!((1..=5).contains(&slowly), "{slowly}");
    let deceived = changes(|_, taken| if taken == 0 { 4_300 } else { 6_000 });
    // 4, 8, 16, then 32 seconds: twenty rises in ten minutes, not hundreds.
    assert!((10..=45).contains(&deceived), "{deceived}");
}

/// A rise that held gives the short delay back.
#[test]
fn a_rise_that_held_forgets_the_failures() {
    let asks = [ask(share(1))];
    let mut fit = Fit::default();
    let mut now = Instant::now();
    now = hold(&mut fit, &asks, 2_000, now, 1);
    for _ in 0..3 {
        now = hold(&mut fit, &asks, 9_000, now, 9);
        now = hold(&mut fit, &asks, 2_000, now, 1);
    }
    assert!(fit.patience > RAISE_AFTER);
    now = hold(&mut fit, &asks, 9_000, now, 60);
    hold(&mut fit, &asks, 2_000, now, 1);
    assert_eq!((fit.taken, fit.patience), (1, RAISE_AFTER));
}

/// Nothing is lowered on a guess: a version never received yet weighs nothing
/// against its viewer. It is only served, on a link known to be short, if its
/// usual weight fits.
#[test]
fn only_measured_bitrates_lower_a_viewer() {
    let unknown = Weight {
        measured: None,
        usual: 4_200,
    };
    let guessed = Ask {
        full: unknown,
        ..ask(share(1))
    };
    let mut fit = Fit::default();
    let now = hold(&mut fit, &[guessed], 2_000, Instant::now(), 5);
    assert_eq!(fit.taken, 0);
    let now = hold(&mut fit, &[ask(share(1))], 2_000, now, 1);
    assert_eq!(fit.taken, 1);
    let new = Ask {
        full: unknown,
        ..ask(share(2))
    };
    // Two light versions and their sounds: 1,900 kbit/s.
    fit.follow_views(&[ask(share(1)), new], Some(2_200));
    assert_eq!(fit.served(&new).version, LIGHT);
    // The new one takes the place of the first.
    hold(&mut fit, &[ask(share(1))], 2_000, now, 1);
    fit.follow_views(&[new], Some(2_000));
    assert_eq!(fit.served(&new).version, LIGHT);
}

/// What is lowered stays so when the list changes, and nothing else goes down
/// for a video that leaves it.
#[test]
fn a_change_of_views_keeps_the_place_on_the_ladder() {
    let asks = four();
    let mut fit = Fit::default();
    let now = hold(&mut fit, &asks, enough_for(8_900), Instant::now(), 1);
    assert_eq!(served(&fit, &asks), RUNGS[2].0);
    // The last webcam turns off: the first one stays light, no share follows.
    let left = [asks[0], asks[1], asks[3]];
    fit.follow_views(&left, Some(enough_for(8_900)));
    let expected = [(LIGHT, false), (FULL, true), (FULL, true)];
    assert_eq!(served(&fit, &left), expected);
    // Another one turns on: the last one is the first to go light.
    let more = [asks[0], asks[1], asks[3], ask(webcam(5))];
    fit.follow_views(&more, Some(enough_for(8_900)));
    assert_eq!(fit.served(&more[3]).version, LIGHT);
    assert_eq!(fit.served(&more[0]).version, LIGHT);
    // Nothing watched any more, then the same again on a good link.
    fit.follow_views(&[], Some(20_000));
    fit.follow_link(&asks, 20_000, now);
    assert_eq!(served(&fit, &asks), RUNGS[0].0);
}

/// What the viewer asked light or paused is not lowered: it keeps what it
/// asks for as long as nothing has to be cut.
#[test]
fn light_and_paused_views_have_nothing_to_lower() {
    let asking = |video, version| Ask {
        asked: Served {
            version,
            sound: false,
        },
        ..ask(video)
    };
    let asks = [asking(webcam(1), LIGHT), asking(share(2), None)];
    let mut fit = Fit::default();
    let now = hold(&mut fit, &asks, 400, Instant::now(), 2);
    assert_eq!(fit.taken, 0);
    hold(&mut fit, &asks, 200, now, 1);
    assert_eq!(served(&fit, &asks), [(None, false), (None, false)]);
}

/// The bitrate to look for lets everything come back up.
#[test]
fn the_desired_bitrate_makes_the_top_affordable() {
    let asks = four();
    let mut fit = Fit::default();
    let now = hold(&mut fit, &asks, 1_000, Instant::now(), 1);
    assert_eq!(fit.taken, 8);
    let measured = asks.into_iter().map(|mut ask| {
        ask.full.usual = 100;
        ask
    });
    let asks: Vec<Ask> = measured.collect();
    let desired = Desired::of(&asks);
    // Even if the session was told of a tenth less.
    hold(&mut fit, &asks, desired.asked / 11 * 10, now, 5);
    assert_eq!(fit.taken, 0);
    assert_eq!(desired.asked, desired.full);
    assert_eq!(Desired::of(&[]), Desired::default());
}

/// A view asked light is served with less than what is looked for: the rest is
/// for when it grows.
#[test]
fn the_full_version_of_a_light_view_is_looked_for_too() {
    let mut light = ask(webcam(1));
    light.asked.version = LIGHT;
    (light.full.usual, light.light.usual) = (1_600, 330);
    let desired = Desired::of(&[light]);
    assert_eq!((desired.asked, desired.full), (375, 2_000));
}

/// A sender short of bandwidth may send a full version lighter than the light
/// one: a viewer whose link carries neither goes on down all the same.
#[test]
fn a_light_version_heavier_than_the_full_one_is_cut() {
    let mut fit = Fit::default();
    let now = hold(&mut fit, &[ask(share(1))], 1_100, Instant::now(), 1);
    assert_eq!(fit.taken, 1);
    let starved = Ask {
        full: measured(50),
        ..ask(share(1))
    };
    hold(&mut fit, &[starved], 600, now, 1);
    assert_eq!(served(&fit, &[starved]), [(None, true)]);
}
