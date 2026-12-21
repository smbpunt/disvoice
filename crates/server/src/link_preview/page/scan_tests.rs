//! The scanner of the head: what it reads, where it stops, and its bounds
//! on hostile pages (F419).

use std::time::{Duration, Instant};

use super::read;
use super::scan::{Head, MAX_TAGS, scan};
use crate::link_preview::reading::{Response, STATUS_OK};
use crate::link_preview::test_random::Xorshift;

const MIB: usize = 1024 * 1024;

/// Ceiling of one hostile page of 1 MiB: the plan target (20 ms) in an
/// optimized build; a debug build on a loaded machine gets more room.
const HOSTILE_CEILING: Duration = if cfg!(debug_assertions) {
    Duration::from_millis(500)
} else {
    Duration::from_millis(20)
};

/// Most the time may grow when the input doubles (linear analysis).
const MAX_RATIO: f64 = 2.5;

fn title(html: &str) -> Option<&[u8]> {
    scan(html.as_bytes()).title
}

#[test]
fn the_scan_stops_at_the_end_of_the_head() {
    let after = "<meta property=og:image content=/late.png><title>Late</title>";
    for stop in ["</head>", "</HEAD >", "<body>", "<BODY class=x>"] {
        let html = format!("<head><meta property=og:title content=T>{stop}{after}");
        let head = scan(html.as_bytes());
        assert_eq!(head.og_title, Some(&b"T"[..]), "{stop}");
        assert_eq!((head.og_image, head.title), (None, None), "{stop}");
    }
    // `</header>` and `<bodyx>` are not the end of the head.
    assert_eq!(
        title("<head></header><bodyx><title>T</title>"),
        Some(&b"T"[..])
    );
}

#[test]
fn raw_text_and_comments_are_skipped() {
    let html = "<head><!-- <title>Comment</title> --><script>var a = '<title>Script</title>';\
        </script><style>/*<title>Style</title>*/</style><noscript><title>No</title></noscript>\
        <textarea><title>Area</title></textarea><title>Real &lt;</title ></head>";
    assert_eq!(title(html), Some(&b"Real &lt;"[..]));
    // A raw text element closed by a longer name is not closed.
    let html = "<head><script></scripts><title>No</title></script><title>Yes</title>";
    assert_eq!(title(html), Some(&b"Yes"[..]));
}

#[test]
fn attributes_are_read_with_any_quoting() {
    let html = "<head><meta content=\"double\" property='og:title'>\
        <meta name=description content=unquoted/>\
        <meta\nPROPERTY = \"OG:SITE_NAME\"\ncontent = 'spaced' >\
        <meta property=og:description content=\"a > b\"><meta charset='koi8-r'></head>";
    let head = scan(html.as_bytes());
    assert_eq!(head.og_title, Some(&b"double"[..]));
    assert_eq!(head.description, Some(&b"unquoted/"[..]));
    assert_eq!(head.og_site_name, Some(&b"spaced"[..]));
    assert_eq!(head.og_description, Some(&b"a > b"[..]));
    assert_eq!(head.charset, Some(&b"koi8-r"[..]));
}

#[test]
fn the_first_value_wins_and_other_tags_are_ignored() {
    let html = "<head><title>One</title><title>Two</title>\
        <meta property=og:title content=A><meta property=og:title content=B>\
        <meta property=og:image:url content=/x.png><meta name=twitter:title content=Tw>\
        <meta property=og:url content=https://other.example/></head>";
    let head = scan(html.as_bytes());
    assert_eq!(head.title, Some(&b"One"[..]));
    assert_eq!(head.og_title, Some(&b"A"[..]));
    assert_eq!(head.og_image, None);
}

#[test]
fn the_number_of_tags_is_capped() {
    let mut html = "<head>".to_owned();
    html.push_str(&"<link>".repeat(MAX_TAGS));
    html.push_str("<title>Too far</title>");
    assert_eq!(title(&html), None);
    let near = format!("<head>{}<title>Near</title>", "<link>".repeat(MAX_TAGS - 2));
    assert_eq!(title(&near), Some(&b"Near"[..]));
}

#[test]
fn constructs_that_never_close_stop_the_scan() {
    for html in [
        "<head><title>Never closed",
        "<head><meta property=og:title content=\"never closed",
        "<head><!-- never closed <title>T</title>",
        "<head><script><title>T</title>",
        "<head><meta property=og:title content=T",
        "<head><!DOCTYPE",
        "<",
        "<head></",
    ] {
        assert_eq!(scan(html.as_bytes()).title, None, "{html}");
    }
    assert_eq!(
        scan(b"<head><meta property=og:title content=\"never closed").og_title,
        None
    );
    assert_eq!(scan(b"<head><a <b <c"), Head::default());
}

/// The four hostile pages of the plan (T140 (d)), of `size` bytes.
#[derive(Debug, Clone, Copy)]
enum Hostile {
    OnlyLessThan,
    ManyMeta,
    UnclosedAttribute,
    DeepNesting,
}

fn hostile(kind: Hostile, size: usize) -> Vec<u8> {
    let mut page = Vec::with_capacity(size + 64);
    match kind {
        Hostile::OnlyLessThan => page.resize(size, b'<'),
        Hostile::ManyMeta => {
            page.extend_from_slice(b"<html><head>");
            while page.len() + 10 <= size {
                page.extend_from_slice(b"<meta a=b>");
            }
        }
        Hostile::UnclosedAttribute => {
            page.extend_from_slice(b"<html><head><meta property=\"og:title\" content=\"");
            page.resize(size, b'a');
        }
        Hostile::DeepNesting => {
            page.extend_from_slice(b"<html><head>");
            let per_level = size / 10_000;
            for _ in 0..10_000 {
                page.extend_from_slice(b"<div class=\"");
                page.resize(page.len() + per_level.saturating_sub(14), b'x');
                page.extend_from_slice(b"\">");
            }
        }
    }
    page
}

/// Best time of `passes` readings of the page.
fn best_time(page: &[u8], passes: usize) -> Duration {
    let url = url::Url::parse("https://example.com/").unwrap();
    let response = Response {
        status: STATUS_OK,
        content_type: None,
        body: page,
    };
    (0..passes)
        .map(|_| {
            let start = Instant::now();
            std::hint::black_box(read(&url, std::hint::black_box(&response)));
            start.elapsed()
        })
        .min()
        .unwrap_or_default()
}

/// The best times of the half and the whole page, and their ratio.
fn measure(full: &[u8], half: &[u8]) -> (Duration, Duration, f64) {
    let full_time = best_time(full, 7);
    let half_time = best_time(half, 7);
    // Below a millisecond, the time is noise rather than growth.
    let ratio = full_time.as_secs_f64() / half_time.as_secs_f64().max(0.001);
    (half_time, full_time, ratio)
}

/// Measures taken again before failing: a machine under load (the whole
/// workspace testing at once) can slow one series down; the bounds stay
/// the same, the best series counts.
const SERIES: usize = 5;

#[test]
fn hostile_pages_of_one_mib_are_read_in_bounded_linear_time() {
    for kind in [
        Hostile::OnlyLessThan,
        Hostile::ManyMeta,
        Hostile::UnclosedAttribute,
        Hostile::DeepNesting,
    ] {
        let full = hostile(kind, MIB);
        let half = hostile(kind, MIB / 2);
        assert!(full.len() <= MIB);
        let within = |(_, full_time, ratio): &(Duration, Duration, f64)| {
            *full_time < HOSTILE_CEILING && *ratio <= MAX_RATIO
        };
        let mut series = Vec::new();
        for _ in 0..SERIES {
            let measured = measure(&full, &half);
            let done = within(&measured);
            series.push(measured);
            if done {
                break;
            }
        }
        let last = series.last().copied().unwrap_or_default();
        assert!(
            within(&last),
            "{kind:?}: half, full, ratio of each series {series:?}"
        );
    }
}

#[test]
fn property_reading_any_bytes_ends_without_panicking() {
    let url = url::Url::parse("https://example.com/a/").unwrap();
    let seed = b"<html><head><meta charset=utf-8><title>T &amp; &#x41;</title>\
        <meta property=og:image content='//x.example/a.png'><script>x</script><!-- c -->";
    let alphabet = b"<>/!-='\"&#;x tmeaiglhdcrpbsnoy?\n\xc3\xa9\xff\x00";
    let mut rng = Xorshift(0xD1B5_4A32_D192_ED03);
    for round in 0..4_000 {
        let mut page = seed.to_vec();
        let edits = rng.below(16);
        for _ in 0..edits {
            let at = rng.below(page.len() + 1);
            let byte = if round % 2 == 0 {
                alphabet[rng.below(alphabet.len())]
            } else {
                u8::try_from(rng.next() & 0xFF).unwrap()
            };
            match rng.below(3) {
                0 if at < page.len() => page[at] = byte,
                1 if at < page.len() => {
                    page.remove(at);
                }
                _ => page.insert(at, byte),
            }
        }
        if round % 4 == 3 {
            page = (0..rng.below(2048))
                .map(|_| u8::try_from(rng.next() & 0xFF).unwrap())
                .collect();
        }
        for content_type in [None, Some("text/html; charset=utf-16"), Some("charset=\"")] {
            let response = Response {
                status: STATUS_OK,
                content_type,
                body: &page,
            };
            let _ = read(&url, &response);
        }
    }
}
