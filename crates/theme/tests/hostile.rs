//! Files made to hurt: whatever the bytes, an answer, no panic, and bounded
//! time, memory and stack (F500, F507).

mod common;

use common::{Rng, imported};
use disvoice_theme::{
    BuiltIn, ImageTones, MAX_PROBLEMS, MAX_THEME_BYTES, ProblemKind, Rejected, Rgb, Theme,
};

/// Damaged files tried.
const RUNS: usize = 3_000;

/// Smallest stack this code runs on: that of the background threads of macOS.
const STACK: usize = 512 * 1024;

fn on_a_small_stack(test: impl FnOnce() + Send + 'static) {
    let thread = std::thread::Builder::new().stack_size(STACK).spawn(test);
    thread.unwrap().join().unwrap();
}

/// What always holds of an answer.
fn check(file: &[u8]) {
    match Theme::parse(file) {
        Ok(theme) => {
            let tones = ImageTones {
                lightest: Rgb::new(255, 255, 255),
                darkest: Rgb::new(0, 0, 0),
            };
            for warning in theme.contrast_warnings(Some(tones)) {
                assert!((1.0..4.5).contains(&warning.ratio), "{warning:?}");
            }
        }
        Err(rejected) => {
            check_rejected(&rejected, file);
        }
    }
}

fn check_rejected(rejected: &Rejected, file: &[u8]) {
    let problems = rejected.problems();
    assert!((1..=MAX_PROBLEMS).contains(&problems.len()));
    assert!(rejected.more() == 0 || problems.len() == MAX_PROBLEMS);
    let lines = file.iter().filter(|byte| **byte == b'\n').count() as u32 + 1;
    for problem in problems {
        assert!(problem.line.is_none_or(|line| (1..=lines).contains(&line)));
        assert!(problem.key.chars().count() < 128, "{}", problem.key);
        assert!(!problem.key.chars().any(char::is_control));
    }
    assert!(problems.is_sorted_by_key(|problem| problem.line));
}

/// Pieces that mean something to the reader.
const PIECES: &[&str] = &[
    "\n",
    "\r\n",
    "\r",
    "\0",
    "\"",
    "'",
    "\"\"\"",
    "'''",
    "\\",
    "\\u0000",
    "\\U0010FFFF",
    "#",
    "[",
    "]",
    "[[",
    "]]",
    "{",
    "}",
    "=",
    ",",
    ".",
    "a.b.c.d",
    "nan",
    "inf",
    "-1",
    "1e999",
    "0x7F",
    "9223372036854775807",
    "99999999999999999999",
    "1979-05-27",
    "true",
    "\u{202E}",
    "\u{FEFF}",
    "\u{0}",
    "é",
    "[colors]",
    "[backdrop]",
    "[[backdrop.blobs]]",
    "format = 1",
    "format = 2",
    "text = \"#FFFFFF\"",
    "stops = []",
    "\"#FFFFFF 101%\"",
    "\"#12345\"",
    " 100%",
];

fn damage(file: &mut Vec<u8>, rng: &mut Rng) {
    let at = rng.below(file.len() + 1);
    let end = (at + rng.below(200)).min(file.len());
    match rng.below(12) {
        0 => file.truncate(at),
        1 => {
            if let Some(byte) = file.get_mut(at) {
                *byte = rng.below(256) as u8;
            }
        }
        2 => drop(file.drain(at..end)),
        3 => {
            let copy = file[at..end].to_vec();
            let to = rng.below(file.len() + 1);
            file.splice(to..to, copy);
        }
        4 => file.splice(at..end, *b"\n").for_each(drop),
        // Still TOML, most often: another number or another color.
        5..=9 => {
            let mut digits = file.iter_mut().skip(at);
            if let Some(digit) = digits.find(|byte| byte.is_ascii_digit()) {
                *digit = b'0' + rng.below(10) as u8;
            }
        }
        _ => {
            let piece = PIECES[rng.below(PIECES.len())];
            file.splice(at..at, piece.bytes());
        }
    }
}

#[test]
fn damaged_files_always_get_an_answer() {
    on_a_small_stack(|| {
        let bases: Vec<String> = BuiltIn::ALL.into_iter().map(imported).collect();
        let mut rng = Rng::new(0x0D15_701C);
        let mut accepted = 0;
        for run in 0..RUNS {
            let mut file = bases[run % bases.len()].clone().into_bytes();
            for _ in 0..=rng.below(4) {
                damage(&mut file, &mut rng);
            }
            check(&file);
            accepted += usize::from(Theme::parse(&file).is_ok());
        }
        // Both answers are met, or the damage teaches nothing.
        assert!((RUNS / 100..RUNS / 2).contains(&accepted), "{accepted}");
    });
}

#[test]
fn files_cut_anywhere_always_get_an_answer() {
    let file = imported(BuiltIn::LightLines);
    for end in 0..file.len() {
        check(&file.as_bytes()[..end]);
    }
}

#[test]
fn random_files_always_get_an_answer() {
    on_a_small_stack(|| {
        let mut rng = Rng::new(7);
        for _ in 0..RUNS {
            let length = rng.below(400);
            let bytes: Vec<u8> = (0..length).map(|_| rng.below(256) as u8).collect();
            check(&bytes);
            let pieces = (0..rng.below(60)).map(|_| PIECES[rng.below(PIECES.len())]);
            check(pieces.collect::<String>().as_bytes());
        }
    });
}

/// Only one problem, and which.
fn only(file: &[u8]) -> ProblemKind {
    let rejected = Theme::parse(file).unwrap_err();
    assert_eq!((rejected.problems().len(), rejected.more()), (1, 0));
    rejected.problems()[0].kind.clone()
}

/// F499: 16 KiB, and not one byte more, whatever they are.
#[test]
fn the_weight_is_checked_first() {
    let mut file = imported(BuiltIn::Neon);
    file.push('#');
    file.extend(std::iter::repeat_n('x', 16_384 - file.len()));
    assert_eq!(file.len(), MAX_THEME_BYTES);
    assert!(Theme::parse(file.as_bytes()).is_ok());
    file.push('x');
    assert_eq!(only(file.as_bytes()), ProblemKind::TooHeavy);
    assert_eq!(only(&vec![0xFF; 100_000_000]), ProblemKind::TooHeavy);
}

/// `toml_edit` takes each of these, but the last three, and the first ones
/// overflow the stack once freed.
#[test]
fn deep_files_are_refused_without_a_deep_stack() {
    on_a_small_stack(|| {
        let dotted = "a.".repeat(78);
        let deep = |levels: usize| {
            let open = format!("{dotted}a = {{ ").repeat(levels);
            format!("x = {{ {open}b = 1{} }}", " }".repeat(levels))
        };
        for file in [
            deep(75),
            deep(10),
            format!("{dotted}a = 1"),
            format!("x = {}{}", "[".repeat(100), "]".repeat(100)),
            format!("x = {}{}", "{ a = ".repeat(100), "}".repeat(100)),
            format!("[{}a]", "a.".repeat(8_000)),
            "[".repeat(16_000),
            "{".repeat(16_000),
        ] {
            assert!(file.len() <= MAX_THEME_BYTES);
            assert_eq!(only(file.as_bytes()), ProblemKind::Malformed);
        }
    });
}

/// F500: beyond 50, the rest is counted.
#[test]
fn the_list_of_problems_is_bounded() {
    let with = |extra: usize| {
        let lines = (0..extra).map(|n| format!("k{n} = 1\n"));
        let file = lines.collect::<String>() + &imported(BuiltIn::Neon);
        Theme::parse(file.as_bytes()).unwrap_err()
    };
    let rejected = with(50);
    assert_eq!((rejected.problems().len(), rejected.more()), (50, 0));
    let rejected = with(51);
    assert_eq!((rejected.problems().len(), rejected.more()), (50, 1));
    assert_eq!(rejected.problems()[49].line, Some(50));
    let rejected = with(1_000);
    assert_eq!((rejected.problems().len(), rejected.more()), (50, 950));
}

/// The name of an unknown key is shown to someone: neither long, nor able to
/// reverse the text around it.
#[test]
fn an_unknown_key_is_safe_to_show() {
    let long = "a".repeat(5_000);
    let file = format!(
        "\"\\u202Egnp\" = 1\n{long} = 1\n\"\" = 1\n{}",
        imported(BuiltIn::Neon)
    );
    let rejected = Theme::parse(file.as_bytes()).unwrap_err();
    let keys: Vec<&str> = rejected.problems().iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["\u{FFFD}gnp", &long[..64], "\"\""]);
}
