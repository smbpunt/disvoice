//! Limits of the videos and right to send a webcam in the file (F469 to
//! F475): each key read, rendered, compared, described and patched, its
//! default when absent, and what is refused, with its line.

use disvoice_protocol::{
    Bitrate, ChannelKind, FrameRate, ShareDefinition, SharePolicy, VideoBitrate, VideoDefinition,
    VideoLimits, WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
};
use toml_edit::DocumentMut;

use super::super::diff::{Change, diff};
use super::super::parse::{Problem, parse};
use super::super::patch::patch;
use super::super::plan::Plan;
use super::super::rebase::rebase;
use super::super::render::render;
use super::super::vocabulary::definition_word;
use super::{Counts, FIXTURE, assert_fully_commented, doc, edited};

/// The fixture with `key = value` at the root, on line 9.
fn with(key: &str, value: &str) -> String {
    edited(
        "default_bitrate_kbps = 64\n",
        &format!("default_bitrate_kbps = 64\n{key} = {value}\n"),
    )
}

/// Each key: another value than its default, the limits it gives, the text of
/// the plan.
fn keys() -> [(&'static str, &'static str, VideoLimits, &'static str); 6] {
    let new = VideoLimits::default();
    let share_definition = ShareDefinition::new(VideoDefinition::P720).unwrap();
    let webcam_definition = WebcamDefinition::new(VideoDefinition::P480).unwrap();
    [
        (
            "share_max_definition",
            "\"720p\"",
            VideoLimits {
                share_definition,
                ..new
            },
            "passe la définition maximale d'un partage d'écran de 1440p à 720p",
        ),
        (
            "share_max_frame_rate",
            "30",
            VideoLimits {
                share_frame_rate: FrameRate::Fps30,
                ..new
            },
            "passe le rythme maximal d'un partage d'écran de 60 à 30 images par seconde",
        ),
        (
            "share_max_bitrate_kbps",
            "6000",
            VideoLimits {
                share_bitrate: VideoBitrate::from_kbps(6000).unwrap(),
                ..new
            },
            "passe le débit maximal d'un partage d'écran de 8000 à 6000 kbit/s",
        ),
        (
            "webcams_per_channel",
            "16",
            VideoLimits {
                webcams_per_channel: WebcamsPerChannel::new(16).unwrap(),
                ..new
            },
            "passe le nombre maximal de webcams par canal de 8 à 16",
        ),
        (
            "webcam_max_definition",
            "\"480p\"",
            VideoLimits {
                webcam_definition,
                ..new
            },
            "passe la définition maximale d'une webcam de 1080p à 480p",
        ),
        (
            "webcam_max_bitrate_kbps",
            "500",
            VideoLimits {
                webcam_bitrate: WebcamBitrate::new(500).unwrap(),
                ..new
            },
            "passe le débit maximal d'une webcam de 3000 à 500 kbit/s",
        ),
    ]
}

/// F475: absent, each limit has its default; set, the file reads back the
/// same once rendered, with a comment on each key.
#[test]
fn each_limit_is_read_and_rendered() {
    let absent = doc(FIXTURE);
    assert_eq!(absent.settings().video, VideoLimits::default());
    let rendered = render(&absent);
    assert_eq!(doc(&rendered), absent);
    for (key, value, limits, _) in keys() {
        assert!(rendered.contains(&format!("\n{key} = ")), "{key} rendered");
        let set = doc(&with(key, value));
        assert_eq!(set.settings().video, limits, "{key}");
        let rendered = render(&set);
        assert!(rendered.contains(&format!("\n{key} = {value}\n")), "{key}");
        assert_eq!(doc(&rendered), set, "{key}");
        assert_fully_commented(&rendered);
    }
}

/// F475: each limit alone is a `modify` of the plan that names it, and the
/// file is patched both ways, on its line only.
#[test]
fn each_limit_is_planned_and_patched_alone() {
    let before = doc(FIXTURE);
    for (key, value, limits, text) in keys() {
        let after = doc(&with(key, value));
        let changes = diff(&before, &after);
        let expected = Change::SetVideoLimits {
            from: VideoLimits::default(),
            to: limits,
        };
        assert_eq!(changes, std::slice::from_ref(&expected), "{key}");
        let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
        assert!(!plan.has_deletions());
        assert_eq!(plan.lines(), [text]);

        let mut toml: DocumentMut = FIXTURE.parse().unwrap();
        patch(&mut toml, &changes).unwrap();
        let patched = toml.to_string();
        assert_eq!(doc(&patched), after, "{patched}");
        assert_fully_commented(&patched);
        for (other, ..) in keys() {
            let written = patched.contains(&format!("\n{other} = "));
            assert_eq!(written, other == key, "{other} for {key}");
        }
        patch(&mut toml, &diff(&after, &before)).unwrap();
        assert_eq!(doc(&toml.to_string()), before, "{key}");
    }
}

/// Several limits at once are one change; one set by a client while the file
/// was changing another is kept (F81).
#[test]
fn a_limit_of_the_file_leaves_the_others_alone() {
    let [(.., share, _), (.., rate, _), ..] = keys();
    let both = VideoLimits {
        share_frame_rate: rate.share_frame_rate,
        ..share
    };
    let change = |from, to| [Change::SetVideoLimits { from, to }];
    let described = Plan::new(
        &doc(FIXTURE),
        &rebase(&doc(FIXTURE), &change(VideoLimits::default(), both)).unwrap(),
        &Counts::default(),
    );
    assert_eq!(
        described.unwrap().lines(),
        [
            "passe la définition maximale d'un partage d'écran de 1440p à 720p, \
          le rythme maximal d'un partage d'écran de 60 à 30 images par seconde"
        ]
    );
    // The client set the frame rate; the file, read before, the definition.
    let current = doc(&with("share_max_frame_rate", "30"));
    let rebased = rebase(&current, &change(VideoLimits::default(), share)).unwrap();
    assert_eq!(rebased.settings().video, both);
}

/// F470, F472, F473: only the values of the requirements, each refusal on its
/// line, with its reason.
#[test]
fn limits_out_of_bounds_are_refused_with_their_line() {
    let definitions = [
        VideoDefinition::P480,
        VideoDefinition::P720,
        VideoDefinition::P1080,
        VideoDefinition::P1440,
    ];
    let accepted = |key: &str| {
        definitions.map(|definition| {
            parse(&with(key, &format!("\"{}\"", definition_word(definition)))).is_ok()
        })
    };
    assert_eq!(accepted("share_max_definition"), [false, true, true, true]);
    assert_eq!(accepted("webcam_max_definition"), [true, true, true, false]);
    for (key, inside) in [
        ("webcams_per_channel", ["1", "16"]),
        ("webcam_max_bitrate_kbps", ["500", "6000"]),
        ("share_max_frame_rate", ["30", "60"]),
        ("share_max_bitrate_kbps", ["1000", "20000"]),
    ] {
        for value in inside {
            assert!(parse(&with(key, value)).is_ok(), "{key} = {value}");
        }
    }
    let share = "\"720p\", \"1080p\" ou \"1440p\" attendu";
    let webcam = "\"480p\", \"720p\" ou \"1080p\" attendu";
    for (field, value, reason) in [
        ("share_max_definition", "\"480p\"", share),
        ("share_max_definition", "\"p720\"", share),
        ("webcam_max_definition", "\"1440p\"", webcam),
        ("share_max_frame_rate", "45", "30 ou 60 attendu"),
        ("share_max_frame_rate", "\"60\"", "30 ou 60 attendu"),
        ("webcams_per_channel", "0", "de 1 à 16"),
        ("webcams_per_channel", "17", "de 1 à 16"),
        ("webcam_max_bitrate_kbps", "499", "de 500 à 6000 kbit/s"),
        ("webcam_max_bitrate_kbps", "6001", "de 500 à 6000 kbit/s"),
    ] {
        let error = parse(&with(field, value)).unwrap_err();
        let reason = reason.to_owned();
        assert_eq!(error.problem, Problem::InvalidValue { field, reason });
        assert_eq!(error.location.line, 9, "{field} = {value}");
    }
    for value in ["999", "20001"] {
        let error = parse(&with("share_max_bitrate_kbps", value)).unwrap_err();
        assert_eq!(error.location.line, 9);
    }
}

/// The fixture whose voice channel « Partie » has this right.
fn with_webcam(value: &str) -> String {
    edited(
        "bitrate_kbps = 96\n",
        &format!("bitrate_kbps = 96\nwebcam = {value}\n"),
    )
}

/// F469, F475: the right of a voice channel, everyone when absent, always
/// written, apart from the one to share; described and patched.
#[test]
fn the_webcam_right_of_a_channel_is_read_planned_and_patched() {
    let right = |text: &str| match doc(text).categories()[1].channels[0].settings.kind {
        ChannelKind::Voice {
            bitrate,
            share,
            webcam,
            playback,
        } => {
            assert_eq!(playback, disvoice_protocol::PlaybackPolicy::Everyone);
            assert_eq!(bitrate, Bitrate::from_kbps(96).unwrap());
            assert_eq!(share, SharePolicy::Everyone);
            webcam
        }
        ChannelKind::Text => panic!("voice expected"),
    };
    let before = doc(FIXTURE);
    assert_eq!(right(FIXTURE), SharePolicy::Everyone);
    assert_eq!(
        render(&before).matches("\nwebcam = \"everyone\"").count(),
        2
    );
    for (value, policy, text) in [
        (
            "\"admins\"",
            SharePolicy::Admins,
            "webcam réservée aux admins",
        ),
        ("\"nobody\"", SharePolicy::Nobody, "webcam interdite"),
    ] {
        let after = doc(&with_webcam(value));
        assert_eq!(right(&with_webcam(value)), policy);
        assert_eq!(doc(&render(&after)), after);
        assert_fully_commented(&render(&after));
        let plan = Plan::new(&before, &after, &Counts::default()).unwrap();
        assert_eq!(plan.lines(), [format!("modifie #Partie : {text}")]);
        let mut toml: DocumentMut = FIXTURE.parse().unwrap();
        patch(&mut toml, plan.changes()).unwrap();
        assert_eq!(doc(&toml.to_string()), after);
        patch(&mut toml, &diff(&after, &before)).unwrap();
        assert_eq!(right(&toml.to_string()), SharePolicy::Everyone);
    }
}

/// A new channel says its right when it is not the default one.
#[test]
fn a_created_channel_says_its_webcam_right() {
    let created = |right: &str| {
        let block =
            format!("[[channels]]\nname = \"scène\"\ntype = \"voice\"\n{right}\n# L'accueil.");
        let after = doc(&edited("# L'accueil.", &block));
        let plan = Plan::new(&doc(FIXTURE), &after, &Counts::default()).unwrap();
        plan.lines()
            .iter()
            .find(|line| line.starts_with("crée"))
            .unwrap()
            .clone()
    };
    assert!(!created("").contains("webcam"));
    let admins = created("webcam = \"admins\"\n");
    assert!(admins.ends_with("webcam réservée aux admins"), "{admins}");
}

#[test]
fn a_text_channel_or_an_unknown_word_is_refused_with_its_line() {
    let text = edited(
        "type = \"text\"\n",
        "type = \"text\"\nwebcam = \"everyone\"\n",
    );
    let error = parse(&text).unwrap_err();
    let line = |text: &str| text.lines().position(|l| l.starts_with("webcam")).unwrap() + 1;
    assert_eq!(error.location.line, line(&text));
    let reason = "un canal texte n'a pas de webcam".to_owned();
    let field = "webcam";
    assert_eq!(error.problem, Problem::InvalidValue { field, reason });
    let error = parse(&with_webcam("\"members\"")).unwrap_err();
    assert_eq!(error.location.line, line(&with_webcam("\"members\"")));
}
