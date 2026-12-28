use std::time::Duration;

use disvoice_protocol::{PlaybackMedia, PlaybackSpeed, YoutubeLink};

use super::{
    Action, ChatCommand, CommandFault, CommandWord, SeekTo, Wanted, complete, proposed, read,
};

const LINK: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

fn well(draft: &str) -> ChatCommand {
    read(draft).unwrap().unwrap()
}

fn fault(draft: &str) -> CommandFault {
    read(draft).unwrap().unwrap_err()
}

fn at(seconds: u64) -> ChatCommand {
    act(Action::Seek(SeekTo::At(Duration::from_secs(seconds))))
}

/// On what plays, without saying which one.
fn act(action: Action) -> ChatCommand {
    ChatCommand::Act(None, action)
}

#[test]
fn f514_each_word_alone_is_read() {
    for (draft, action) in [
        ("!pause", Action::Pause),
        ("!resume", Action::Resume),
        ("!skip", Action::Skip),
        ("!queue", Action::Queue),
        ("!stop", Action::Stop),
        ("!clear", Action::Clear),
    ] {
        assert_eq!(well(draft), act(action));
        assert_eq!(action.word().written(), draft);
        for more in ["now", "music now", "musiques"] {
            let alone = CommandFault::Alone(action.word());
            assert_eq!(fault(&format!("{draft} {more}")), alone);
        }
    }
}

/// F514: which one, right after the word and before the rest, in either
/// language and any case.
#[test]
fn f514_a_command_names_the_music_or_the_video() {
    let (music, video) = (PlaybackMedia::Music, PlaybackMedia::Video);
    for (written, media) in [
        ("musique", music),
        ("music", music),
        ("MUSIQUE", music),
        ("vidéo", video),
        ("video", video),
        ("VIDÉO", video),
    ] {
        let ten = SeekTo::Forward(Duration::from_secs(10));
        for (word, value, action) in [
            ("!pause", "", Action::Pause),
            ("!resume", "", Action::Resume),
            ("!skip", "", Action::Skip),
            ("!queue", "", Action::Queue),
            ("!stop", "", Action::Stop),
            ("!clear", "", Action::Clear),
            ("!seek", "+10", Action::Seek(ten)),
            ("!remove", "3", Action::Remove(3)),
            ("!speed", "2", Action::Speed(PlaybackSpeed::Double)),
        ] {
            let draft = format!("{word} {written}  {value}");
            assert_eq!(well(&draft), ChatCommand::Act(Some(media), action));
        }
    }
    // After the value, it is not read; alone, the value is missing.
    assert_eq!(fault("!seek +10 video"), CommandFault::Position);
    assert_eq!(fault("!seek video"), CommandFault::Position);
    assert_eq!(fault("!remove musique"), CommandFault::Number);
    assert_eq!(fault("!speed vidéo"), CommandFault::Speed);
    // A title may start with it.
    assert!(matches!(
        well("!play video killed the radio star"),
        ChatCommand::Launch(PlaybackMedia::Music, Wanted::Title(title))
            if title.as_str() == "video killed the radio star"
    ));
}

#[test]
fn f514_a_launch_takes_a_link_or_a_title() {
    for (word, media) in [
        ("!play", PlaybackMedia::Music),
        ("!watch", PlaybackMedia::Video),
    ] {
        let ChatCommand::Launch(found, Wanted::Link(YoutubeLink::Video(video))) =
            well(&format!("{word} {LINK}"))
        else {
            panic!("a video expected");
        };
        assert_eq!((found, video.as_str()), (media, "dQw4w9WgXcQ"));
        let ChatCommand::Launch(found, Wanted::Title(title)) = well(&format!("{word}  daft punk "))
        else {
            panic!("a title expected");
        };
        assert_eq!((found, title.as_str()), (media, "daft punk"));
    }
    let playlist = "https://www.youtube.com/playlist?list=PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf";
    let read = well(&format!("!play {playlist}"));
    assert!(matches!(
        read,
        ChatCommand::Launch(PlaybackMedia::Music, Wanted::Link(YoutubeLink::Playlist(_)))
    ));
}

#[test]
fn f514_a_launch_says_what_is_wrong() {
    assert_eq!(
        fault("!play"),
        CommandFault::NothingToLaunch(CommandWord::Play)
    );
    assert_eq!(
        fault("!watch  "),
        CommandFault::NothingToLaunch(CommandWord::Watch)
    );
    assert_eq!(
        fault("!watch https://vimeo.com/1234"),
        CommandFault::OtherSite
    );
    assert_eq!(
        fault("!watch https://www.youtube.com/feed/library"),
        CommandFault::NothingToPlay
    );
    assert_eq!(fault("!watch two\nlines"), CommandFault::Title);
    assert_eq!(
        fault(&format!("!play {}", "a".repeat(5000))),
        CommandFault::Title
    );
}

#[test]
fn f514_a_position_is_absolute_or_relative() {
    assert_eq!(well("!seek 1:30"), at(90));
    assert_eq!(well("!seek 1:02:03"), at(3723));
    assert_eq!(well("!seek 83"), at(83));
    let ten = Duration::from_secs(10);
    assert_eq!(well("!seek +10"), act(Action::Seek(SeekTo::Forward(ten))));
    assert_eq!(well("!seek -10"), act(Action::Seek(SeekTo::Back(ten))));
    let huge = format!("!seek {}", u64::MAX);
    assert!(read(&huge).unwrap().is_ok());
    for wrong in [
        "",
        "abc",
        "1:",
        ":30",
        "1:60",
        "1:75:00",
        "1:2:3:4",
        "1:030",
        "+",
        "-",
        "+-3",
        "1.5",
        "99999999999999999999",
        "18446744073709551615:00",
    ] {
        assert_eq!(
            fault(&format!("!seek {wrong}")),
            CommandFault::Position,
            "{wrong}"
        );
    }
}

#[test]
fn f514_a_number_and_a_speed_are_bounded() {
    assert_eq!(well("!remove 3"), act(Action::Remove(3)));
    for wrong in ["", "0", "-1", "deux", "1 2"] {
        assert_eq!(
            fault(&format!("!remove {wrong}")),
            CommandFault::Number,
            "{wrong}"
        );
    }
    for (written, speed) in [
        ("1", PlaybackSpeed::Normal),
        ("1.25", PlaybackSpeed::Faster),
        ("1,25", PlaybackSpeed::Faster),
        ("1,5", PlaybackSpeed::Fast),
        ("2", PlaybackSpeed::Double),
    ] {
        assert_eq!(
            well(&format!("!speed {written}")),
            act(Action::Speed(speed))
        );
    }
    for wrong in ["", "0", "1.75", "3", "x2"] {
        assert_eq!(
            fault(&format!("!speed {wrong}")),
            CommandFault::Speed,
            "{wrong}"
        );
    }
}

#[test]
fn f514_the_case_does_not_matter() {
    assert_eq!(well("!PAUSE"), act(Action::Pause));
    assert_eq!(well("!Speed 2"), well("!speed 2"));
}

#[test]
fn f514_an_unknown_word_is_an_ordinary_message() {
    for draft in [
        "",
        "!",
        "!!!",
        "!bonjour",
        "!playlist",
        "!volume 40",
        "! play",
        "!pause!",
        "pause",
        " !pause",
        "salut !pause",
        "\n!pause",
        "é",
    ] {
        assert_eq!(read(draft), None, "{draft:?}");
    }
}

#[test]
fn f529_the_word_being_typed_offers_what_is_allowed() {
    let offered = [CommandWord::Watch, CommandWord::Pause, CommandWord::Queue];
    assert_eq!(proposed("!", 1, &offered), offered);
    assert_eq!(proposed("!P", 2, &offered), [CommandWord::Pause]);
    assert_eq!(proposed("!wa", 1, &offered), [CommandWord::Watch]);
    let nothing: [CommandWord; 0] = [];
    for (draft, caret) in [
        ("", 0),
        ("!", 0),
        ("!!", 2),
        ("!sk", 3),
        ("!pause", 6),
        ("!watch x", 8),
        ("a !", 3),
        ("!é", 3),
    ] {
        assert_eq!(proposed(draft, caret, &offered), nothing, "{draft:?}");
    }
}

#[test]
fn f529_a_chosen_command_is_written_ready_for_its_value() {
    assert_eq!(
        complete("!wa", CommandWord::Watch),
        ("!watch ".to_owned(), 7)
    );
    assert_eq!(complete("!p", CommandWord::Pause), ("!pause".to_owned(), 6));
    assert_eq!(
        complete("!r  40", CommandWord::Remove),
        ("!remove 40".to_owned(), 8)
    );
}
