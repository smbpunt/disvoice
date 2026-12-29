use disvoice_protocol::{PlaybackSearch, PlaylistId, VideoId};

use super::*;

const BOT: Reason = Reason::AddressRefused(Phrase::NOT_A_BOT);
const TOO_MANY: Reason = refused("HTTP Error 429: Too Many Requests");

/// F520: the messages noted in T203, each with its reason.
#[test]
fn known_errors_give_their_reason() {
    for (said, reason) in [
        (
            "Private video. Sign in if you've been granted access",
            Reason::NotFound,
        ),
        (
            "This video has been removed by the uploader",
            Reason::NotFound,
        ),
        (
            "Video unavailable. This video is unavailable",
            Reason::NotFound,
        ),
        ("This video is not available", Reason::NotFound),
        ("The playlist does not exist.", Reason::NotFound),
        (
            "The uploader has not made this video available in your country",
            Reason::NotPlayable,
        ),
        (
            "Sign in to confirm your age. This video may be inappropriate for some users.",
            Reason::AdultsOnly,
        ),
        (
            "Sign in to confirm you\u{2019}re not a bot. Use --cookies",
            BOT,
        ),
        ("HTTP Error 429: Too Many Requests", TOO_MANY),
        (
            "Video unavailable. This content isn\u{2019}t available, try again later. \
             The current session has been rate-limited by YouTube",
            refused("The current session has been rate-limited by YouTube"),
        ),
        (
            "This content isn't available, try again later",
            refused("This content isn't available, try again later"),
        ),
        (
            "Sign in. YouTube is requiring a captcha challenge before playback",
            refused("YouTube is requiring a captcha challenge before playback"),
        ),
        (
            "Your IP is likely being blocked by YouTube",
            refused("Your IP is likely being blocked by YouTube"),
        ),
        ("Too many requests", refused("Too Many Requests")),
        ("Something went wrong, try again later", Reason::Unknown),
        ("This live stream recording is not available.", Reason::Live),
        ("This live event will begin in 3 hours.", Reason::Live),
        (
            "unable to download video data: HTTP Error 403: Forbidden",
            Reason::LinkRefused,
        ),
        (
            "Unable to download API page: timed out",
            Reason::Unreachable,
        ),
        ("Something new", Reason::Unknown),
    ] {
        let stderr = format!("WARNING: private video\nERROR: [youtube] aaaaaaaaaaa: {said}\n");
        assert_eq!(of_error(&stderr), reason, "{said}");
    }
    assert_eq!(of_error(""), Reason::Unknown);
    assert_eq!(of_error("WARNING: private video"), Reason::Unknown);
}

#[test]
fn a_warning_can_say_why_a_known_video_has_no_sound() {
    assert_eq!(of_missing_sound(""), Reason::NoSound);
    let live = "WARNING: [youtube] a: This live event will begin in 2 days.";
    assert_eq!(of_missing_sound(live), Reason::Live);
}

/// F564: `yt-dlp` can say it in a warning, and end with something vague. A
/// refused link (403) is not a refused address.
#[test]
fn a_refused_address_can_be_said_in_a_warning() {
    let bot = "WARNING: [youtube:tab] Sign in to confirm you\u{2019}re not a bot\n";
    for vague in [
        "",
        "ERROR: [youtube] a: Requested format is not available",
        "ERROR: [youtube] a: Something new",
        "ERROR: [youtube] a: Unable to download API page: timed out",
    ] {
        let stderr = format!("{bot}WARNING: [youtube] a: other\n{vague}\n");
        assert_eq!(of_error(&stderr), BOT, "{vague}");
    }
    // An answer about the video is one: the refusal did not last.
    for (said, reason) in [
        ("Private video", Reason::NotFound),
        (
            "The uploader has not made this video available in your country",
            Reason::NotPlayable,
        ),
    ] {
        let stderr = format!("{bot}ERROR: [youtube] a: {said}");
        assert_eq!(of_error(&stderr), reason);
    }
    let live = format!("{bot}WARNING: [youtube] a: premieres in 2 days\n");
    assert_eq!(of_missing_sound(&live), Reason::Live);
    let odd = format!("WARNING: [youtube] a: HTTP Error 403: Forbidden\n{bot}");
    assert_eq!(of_missing_sound(&odd), BOT);
    let refused = "ERROR: unable to download video data: HTTP Error 403: Forbidden";
    assert_eq!(refusal(refused), None);
}

/// F565: the words of the error rather than those of the warnings around it,
/// and those said before `yt-dlp` was stopped by its duration.
#[test]
fn the_refusal_of_the_error_is_the_one_kept() {
    let video = VideoId::new("a1B2c3D4e5F").unwrap();
    let slowed = "WARNING: [youtube] a: HTTP Error 429: Too Many Requests\n";
    let bot = "Sign in to confirm you\u{2019}re not a bot. Use --cookies\n";
    let error = format!("{slowed}ERROR: [youtube] a: {bot}{slowed}");
    assert_eq!(of_error(&error), BOT);
    let stopped = |said: &str| RunError::too_long(said.as_bytes());
    let job = Job::Describe(&video);
    let warning = format!("{slowed}WARNING: [youtube] a: {bot}WARNING: [youtube] a: other\n");
    assert_eq!(Reason::of_run(&stopped(&warning), job), BOT);
    assert_eq!(Reason::of_run(&stopped(slowed), job), TOO_MANY);
    assert_eq!(Reason::of_run(&stopped(""), job), Reason::Unreachable);
}

/// F565: every known phrase is recognized as itself, and each request that is
/// refused does not write it again.
#[test]
fn phrases_are_those_of_youtube() {
    let phrases = RULES.iter().filter_map(|(_, reason)| match reason {
        Reason::AddressRefused(phrase) => Some((phrase, reason)),
        _ => None,
    });
    assert_eq!(phrases.clone().count(), 7);
    for (phrase, reason) in phrases {
        assert_eq!(of_error(&format!("ERROR: {phrase}")), *reason, "{phrase}");
        assert_eq!(reason.to_string(), "AddressRefused");
    }
    assert_eq!(Reason::LinkRefused.to_string(), "LinkRefused");
}

/// F547, F564: what a member asks comes back in the errors, and must not
/// pass for words of YouTube.
#[test]
fn the_words_of_a_request_are_not_those_of_youtube() {
    let bot = PlaybackSearch::new("Not a Bot").unwrap();
    let captcha = PlaylistId::new("PLcaptcha").unwrap();
    let video = VideoId::new("captcha-abc").unwrap();
    let short = ["E", "ERROR", "[", "bot", "a"].map(|text| PlaybackSearch::new(text).unwrap());
    for text in &short {
        let stderr = format!(
            "ERROR: [youtube:search] query \"{}\" page 1: confirm you are not a bot",
            text.as_str()
        );
        let refused = BOT;
        assert_eq!(
            of_error(&without_the_request(&stderr, Job::Search(text))),
            refused
        );
    }
    let playlist = PlaylistId::new("bot").unwrap();
    let stderr = "ERROR: [youtube:tab] bot: confirm you are not a bot";
    let cleaned = without_the_request(stderr, Job::List(&playlist));
    assert_eq!(of_error(&cleaned), BOT);
    let meaning = |stderr: &str, job| of_error(&without_the_request(stderr, job));
    let late = "Unable to download API page: timed out";
    for (stderr, job, reason) in [
        (
            format!("ERROR: [youtube:search] query \"Not a Bot\" page 1: {late}"),
            Job::Search(&bot),
            Reason::Unreachable,
        ),
        (
            "ERROR: [youtube:search] Not a Bot: confirm you're Not a Bot".into(),
            Job::Search(&bot),
            BOT,
        ),
        (
            "ERROR: [youtube:tab] PLcaptcha: The playlist does not exist. \
             https://www.youtube.com/playlist?list=PLcaptcha"
                .into(),
            Job::List(&captcha),
            Reason::NotFound,
        ),
        (
            format!("WARNING: [youtube] captcha-abc: odd\nERROR: [youtube] captcha-abc: {late}"),
            Job::Describe(&video),
            Reason::Unreachable,
        ),
        (
            "ERROR: [youtube] captcha-abc: HTTP Error 403: Forbidden".into(),
            Job::Sound(&video),
            Reason::LinkRefused,
        ),
    ] {
        assert_eq!(meaning(&stderr, job), reason, "{stderr}");
    }
}

/// No signed link, no IP address, no identifier in the log.
#[test]
fn a_logged_error_keeps_plain_words_only() {
    let stderr = "ERROR: [youtube] a1B2c3D4e5F: refused 192.0.2.20 (2001:db8::5) \
                  https://r1.googlevideo.com/x?ip=1&sig=abc fe::ab HTTP Error 418: No";
    assert_eq!(
        loggable(stderr),
        "ERROR: [youtube] […] refused […] […] […] […] HTTP Error 418: No"
    );
    let letters = "ERROR: [youtube] dQwAbCdEfGh: Something new";
    assert_eq!(loggable(letters), "ERROR: [youtube] […] Something new");
    assert_eq!(loggable("anything https://a"), "no error line");
    let long = format!("ERROR: {}", "word ".repeat(1000));
    assert_eq!(loggable(&long).chars().count(), LOGGED);
}
