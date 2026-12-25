use std::cell::Cell;
use std::rc::Rc;

use disvoice_theme::BuiltIn;

use super::super::blob_images;
use super::*;

/// Everything lets the backdrop move.
const MOVING: BackdropScene = BackdropScene {
    drifts: true,
    window_active: true,
    hidden: false,
    fixed: FixedBackdrop::Off,
    motion: MotionPreference::Full,
};

/// Every reason to be still, alone.
const STILL: [BackdropScene; 5] = [
    BackdropScene {
        drifts: false,
        ..MOVING
    },
    BackdropScene {
        window_active: false,
        ..MOVING
    },
    BackdropScene {
        hidden: true,
        ..MOVING
    },
    BackdropScene {
        fixed: FixedBackdrop::On,
        ..MOVING
    },
    BackdropScene {
        motion: MotionPreference::Reduced,
        ..MOVING
    },
];

/// Timer of the test: counts those that exist.
struct Timer(Rc<Cell<usize>>);

impl Timer {
    fn new(alive: &Rc<Cell<usize>>) -> Self {
        alive.set(alive.get() + 1);
        Self(Rc::clone(alive))
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.0.set(self.0.get() - 1);
    }
}

/// F497: any single reason holds the backdrop still.
#[test]
fn the_backdrop_moves_only_if_nothing_holds_it() {
    assert!(MOVING.moves());
    for scene in STILL {
        assert!(!scene.moves(), "{scene:?}");
    }
}

/// F497: no timer exists while the rule says no, from the first screen on; one
/// alone while it says yes, however many times it is asked.
#[test]
fn a_timer_exists_only_while_the_backdrop_moves() {
    let alive = Rc::new(Cell::new(0));
    let started = Rc::new(Cell::new(0));
    let start = |step: Duration| {
        assert!(step >= Duration::from_secs(1) / 12, "{step:?}");
        started.set(started.get() + 1);
        Timer::new(&alive)
    };
    let now = Instant::now();
    let mut drift = BackdropDrift::default();
    for (round, still) in STILL.into_iter().enumerate() {
        drift.follow(still, now, start);
        assert_eq!(alive.get(), 0, "{still:?}");
        assert_eq!(started.get(), round, "{still:?}");
        for _ in 0..3 {
            drift.follow(MOVING, now, start);
        }
        assert_eq!(alive.get(), 1);
        assert_eq!(started.get(), round + 1);
    }
    drift.follow(STILL[0], now, start);
    assert_eq!(alive.get(), 0);
}

/// F496: the three new themes drift, "Light" and "Dark" do not.
#[test]
fn light_and_dark_never_drift() {
    for theme in BuiltIn::ALL {
        let blobs = theme.theme().unwrap().backdrop.blobs;
        let still = matches!(theme, BuiltIn::Light | BuiltIn::Dark);
        assert_eq!(drifts(&blobs), !still, "{theme:?}");
        for image in blob_images(&blobs).iter().filter(|_| still) {
            for second in 0..30 {
                let moved = Duration::from_secs(second);
                assert_eq!(image.shift(moved, 2.0), BlobShift::default());
            }
        }
    }
    assert!(!drifts(&[]), "a theme without a blob");
}

/// F496: a blob starts from its place, never goes further than its `drift`,
/// uses a good part of it, and comes back.
#[test]
fn a_blob_stays_within_its_reach() {
    for reach in [1.0, 40.0, 60.0] {
        assert_eq!(place(reach, Duration::ZERO), (0.0, 0.0));
        let mut furthest = 0.0_f64;
        for tenth in 0..2_400 {
            let (x, y) = place(reach, Duration::from_millis(tenth * 100));
            furthest = furthest.max(x.hypot(y));
        }
        assert!(furthest <= reach, "{furthest} of {reach}");
        assert!(furthest >= reach / 2.0, "{furthest} of {reach}");
        let (x, y) = place(reach, PERIOD);
        assert!(x.abs() < 1e-6 && y.abs() < 1e-6);
    }
}

/// F496: from one step to the next, end of a turn included and at the
/// largest drift, a blob moves by less than two points.
#[test]
fn a_blob_moves_without_a_jump() {
    let mut before = place(60.0, Duration::ZERO);
    let mut moved = Duration::ZERO;
    while moved < PERIOD * 3 {
        moved += STEP;
        let after = place(60.0, moved);
        let distance = (after.0 - before.0).hypot(after.1 - before.1);
        assert!(distance < 2.0, "{distance} at {moved:?}");
        before = after;
    }
}

/// F497: a stop, however long, leaves the backdrop where it was; it goes on
/// from there. A step held up does not make it jump either.
#[test]
fn a_stop_does_not_move_the_backdrop() {
    let mut now = Instant::now();
    let mut drift = BackdropDrift::default();
    let run = |drift: &mut BackdropDrift<()>, now: &mut Instant, steps: u32| {
        for _ in 0..steps {
            *now += STEP;
            drift.step(*now);
        }
    };
    drift.follow(MOVING, now, |_| ());
    run(&mut drift, &mut now, 60);
    let stopped = drift.moved();
    assert_eq!(stopped, STEP * 60);

    now += STEP / 2;
    drift.follow(STILL[1], now, |_| ());
    now += Duration::from_secs(3_600);
    drift.step(now);
    assert_eq!(drift.moved(), stopped, "a late step, once stopped");
    drift.follow(MOVING, now, |_| ());
    assert_eq!(drift.moved(), stopped);
    run(&mut drift, &mut now, 1);
    assert_eq!(drift.moved(), stopped + STEP);

    now += Duration::from_secs(3_600);
    drift.step(now);
    assert_eq!(drift.moved(), stopped + STEP + LONGEST_STEP);
}

/// The shift is counted in pixels of the screen.
#[test]
fn a_shift_is_in_screen_pixels() {
    let blobs = BuiltIn::Neon.theme().unwrap().backdrop.blobs;
    let image = &blob_images(&blobs)[0];
    // A quarter of a turn: 20 points across, 12 down, for a drift of 40.
    let quarter = PERIOD / 4;
    assert_eq!(image.shift(quarter, 1.0), BlobShift { x: 20, y: 12 });
    assert_eq!(image.shift(quarter, 1.25), BlobShift { x: 25, y: 15 });
    assert_eq!(image.shift(quarter, 2.0), BlobShift { x: 40, y: 24 });
}

/// Whatever the scale factor and the place of the blob, GPUI draws it at the
/// pixel computed, never the one before; still, it is where it was, to the
/// bit.
#[test]
fn a_shifted_blob_is_drawn_on_its_pixel() {
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0, 2.25] {
        for from in [-440.0_f32, -320.0, -260.5, 0.0, 240.0, 680.25] {
            // What `paint_image` does of a place.
            let drawn = |place: f32| (place * scale).floor();
            for by in -140..=140 {
                let shift = BlobShift { x: by, y: -by };
                let (x, y) = shift.place((from, from), scale);
                assert_eq!(drawn(x), drawn(from) + by as f32, "×{scale} {from}");
                assert_eq!(drawn(y), drawn(from) - by as f32, "×{scale} {from}");
            }
            let (x, y) = BlobShift::default().place((from, from), scale);
            assert_eq!([x.to_bits(), y.to_bits()], [from.to_bits(); 2]);
        }
    }
}
