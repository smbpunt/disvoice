use serde_json::json;

use super::*;

const VIDEO: &str = "a1B2c3D4e5-";

fn said(stdout: impl ToString, stderr: &str, success: bool) -> Output {
    Output {
        success,
        stdout: stdout.to_string().into_bytes(),
        stderr: stderr.to_owned(),
    }
}

fn good(stdout: Value) -> Output {
    said(stdout, "", true)
}

fn asked() -> VideoId {
    VideoId::new(VIDEO).unwrap()
}

fn info(changes: Value) -> Value {
    let mut info = json!({"id": VIDEO, "title": "A song", "duration": 212.4,
        "live_status": "not_live", "format_id": "251", "formats": [{"url": "https://x"}]});
    for (field, value) in changes.as_object().unwrap() {
        info[field] = value.clone();
    }
    info
}

fn described(changes: Value) -> Result<Description, Reason> {
    describe(&good(info(changes)), &asked())
}

#[test]
fn a_video_has_its_title_and_its_duration() {
    let description = described(json!({})).unwrap();
    assert_eq!(description.title.as_str(), "A song");
    assert_eq!(description.duration_ms.get(), 212_400);
}

/// F520: each refusal known from the information alone.
#[test]
fn a_video_that_cannot_be_played_says_why() {
    for (changes, reason) in [
        (json!({"live_status": "is_live"}), Reason::Live),
        (
            json!({"live_status": "is_upcoming", "duration": null}),
            Reason::Live,
        ),
        (json!({"live_status": "post_live"}), Reason::Live),
        (json!({"duration": 43_201}), Reason::TooLong),
        (json!({"duration": 1e300}), Reason::TooLong),
        (json!({"format_id": null}), Reason::NoSound),
        (json!({"duration": null}), Reason::NoSound),
        (json!({"duration": -3}), Reason::NoSound),
        (json!({"duration": "212"}), Reason::NoSound),
        (json!({"id": "bbbbbbbbbbb"}), Reason::Unknown),
        (json!({"id": null}), Reason::Unknown),
    ] {
        assert_eq!(described(changes.clone()), Err(reason), "{changes}");
    }
    let private = said("null", "ERROR: [youtube] a: Private video", false);
    assert_eq!(describe(&private, &asked()), Err(Reason::NotFound));
    let nothing = said("", "", false);
    assert_eq!(describe(&nothing, &asked()), Err(Reason::Unknown));
}

/// F547: the title is written by a stranger.
#[test]
fn hostile_titles_are_cleaned() {
    let title = |title: Value| described(json!({"title": title})).unwrap().title;
    for (given, kept) in [
        (json!("  two\n\nlines\t"), "two lines"),
        (json!("a\u{202E}b\u{200B}c\u{0}d"), "abc d"),
        (json!("line\u{2028}break"), "line break"),
        (json!("\u{200B}\n"), VIDEO),
        (json!(""), VIDEO),
        (json!(null), VIDEO),
        (json!({"a": 1}), VIDEO),
        (json!("<b>x</b> 🎵"), "<b>x</b> 🎵"),
    ] {
        assert_eq!(title(given.clone()).as_str(), kept, "{given}");
    }
    let long = title(json!("é".repeat(5_000)));
    assert_eq!(long.as_str().chars().count(), MAX_SOURCE_TEXT_CHARS);
}

#[test]
fn unreadable_answers_are_failures() {
    let deep = "[".repeat(100_000);
    for stdout in [
        "",
        "{",
        "[]",
        "3",
        "\"a\"",
        "{} {}",
        "{\"id\":",
        deep.as_str(),
    ] {
        let output = said(stdout, "", true);
        assert_eq!(describe(&output, &asked()), Err(Reason::Unknown));
        assert_eq!(search(&output), Err(Reason::Unknown));
        let limit = PlaybackCount::new(5).unwrap();
        assert_eq!(list(&output, limit), Err(Reason::Unknown));
    }
}

fn entry(number: usize, changes: Value) -> Value {
    let mut entry = json!({"id": format!("aaaaaaaa{number:03}"), "title": "A song",
        "channel": "A channel", "duration": 60, "live_status": null});
    for (field, value) in changes.as_object().unwrap() {
        entry[field] = value.clone();
    }
    entry
}

/// F517: 5 results, without live streams nor what cannot be launched.
#[test]
fn a_search_gives_five_results_without_live_streams() {
    let mut entries = vec![
        entry(0, json!({"live_status": "is_live", "duration": null})),
        entry(1, json!({"live_status": "is_upcoming"})),
        entry(2, json!({"duration": null})),
        entry(3, json!({"duration": 50_000})),
        entry(4, json!({"id": "--exec"})),
        Value::Null,
        entry(5, json!({"channel": null})),
    ];
    entries.extend((6..20).map(|number| entry(number, json!({}))));
    let results = search(&good(json!({"entries": entries}))).unwrap();
    let ids: Vec<&str> = results
        .as_slice()
        .iter()
        .map(|r| r.video_id.as_str())
        .collect();
    let wanted = [
        "aaaaaaaa005",
        "aaaaaaaa006",
        "aaaaaaaa007",
        "aaaaaaaa008",
        "aaaaaaaa009",
    ];
    assert_eq!(ids, wanted);
    let first = &results.as_slice()[0];
    assert_eq!(first.channel.as_str(), UNKNOWN_CHANNEL);
    assert_eq!(first.duration_ms.get(), 60_000);
    assert_eq!(results.as_slice()[1].channel.as_str(), "A channel");
}

#[test]
fn a_search_without_result_is_not_a_failure() {
    let empty = json!({"entries": []});
    assert_eq!(search(&good(empty.clone())).unwrap().as_slice(), []);
    let refused = said(empty, "ERROR: HTTP Error 429: Too Many Requests", false);
    let Err(Reason::AddressRefused(phrase)) = search(&refused) else {
        panic!("refused expected");
    };
    assert_eq!(phrase.to_string(), "HTTP Error 429: Too Many Requests");
}

/// F519: in order, with the length of the whole playlist.
#[test]
fn a_playlist_gives_its_first_entries() {
    let mut entries = vec![
        entry(0, json!({"title": "[Private video]", "duration": null})),
        entry(1, json!({"duration": 43_201})),
        entry(2, json!({"live_status": "is_live"})),
    ];
    entries.extend((3..250).map(|number| entry(number, json!({}))));
    let output = good(json!({"entries": entries, "playlist_count": 480}));
    let read = |limit| list(&output, PlaybackCount::new(limit).unwrap()).unwrap();
    let listing = read(3);
    assert_eq!(listing.total, 480);
    let videos: Vec<_> = listing
        .videos
        .iter()
        .map(|v| (v.video_id.as_str(), v.duration_ms.map(|d| d.get())))
        .collect();
    let wanted = [
        ("aaaaaaaa000", None),
        ("aaaaaaaa003", Some(60_000)),
        ("aaaaaaaa004", Some(60_000)),
    ];
    assert_eq!(videos, wanted);
    for limit in [50, 200] {
        assert_eq!(read(limit).videos.len(), limit as usize);
    }
}

/// F563: the name of a playlist, written by a stranger; one that says nothing
/// is not known.
#[test]
fn a_playlist_gives_its_name() {
    let limit = PlaybackCount::new(1).unwrap();
    for (given, kept) in [
        (json!("My\nsongs\u{202E}"), Some("My songs")),
        (json!("\u{200B}"), None),
        (json!(null), None),
        (json!(["a"]), None),
    ] {
        let output = good(json!({"entries": [entry(0, json!({}))], "title": given}));
        let title = list(&output, limit).unwrap().title;
        assert_eq!(title.as_ref().map(SourceText::as_str), kept, "{given}");
    }
    let unnamed = good(json!({"entries": [entry(0, json!({}))]}));
    assert_eq!(list(&unnamed, limit).unwrap().title, None);
}

#[test]
fn the_length_of_a_playlist_is_never_less_than_what_was_read() {
    let limit = PlaybackCount::new(1).unwrap();
    for (count, total) in [
        (json!(null), 2),
        (json!(0), 2),
        (json!(-1), 2),
        (json!("many"), 2),
        (json!(9_999_999_999_u64), u32::MAX),
    ] {
        let entries = [entry(0, json!({})), entry(1, json!({}))];
        let output = good(json!({"entries": entries, "playlist_count": count}));
        assert_eq!(list(&output, limit).unwrap().total, total, "{count}");
    }
}
