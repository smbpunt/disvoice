use std::time::Duration;

use disvoice_protocol::{PlaybackMedia, PlaybackSpeed, YoutubeLink};

use super::{ChatCommand, CommandFault, CommandWord, SeekTo, Wanted, complete, proposed, read};

const LINK: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

fn well(draft: &str) -> ChatCommand {
    read(draft).unwrap().unwrap()
}

fn fault(draft: &str) -> CommandFault {
    read(draft).unwrap().unwrap_err()
}

fn at(seconds: u64) -> ChatCommand {
    ChatCommand::Seek(SeekTo::At(Duration::from_secs(seconds)))
}

#[test]
fn f514_each_word_alone_is_read() {
    for (draft, command) in [
        ("!pause", ChatCommand::Pause),
        ("!resume", ChatCommand::Resume),
        ("!skip", ChatCommand::Skip),
        ("!queue", ChatCommand::Queue),
        ("!stop", ChatCommand::Stop),
        ("!clear", ChatCommand::Clear),
    ] {
        assert_eq!(well(draft), command);
        assert_eq!(command.word().written(), draft);
        assert_eq!(
            fault(&format!("{draft} now")),
            CommandFault::Alone(command.word())
        );
    }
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
    assert_eq!(well("!seek +10"), ChatCommand::Seek(SeekTo::Forward(ten)));
    assert_eq!(well("!seek -10"), ChatCommand::Seek(SeekTo::Back(ten)));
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
fn f514_a_number_a_speed_and_a_volume_are_bounded() {
    assert_eq!(well("!remove 3"), ChatCommand::Remove(3));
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
            ChatCommand::Speed(speed)
        );
    }
    for wrong in ["", "0", "1.75", "3", "x2"] {
        assert_eq!(
            fault(&format!("!speed {wrong}")),
            CommandFault::Speed,
            "{wrong}"
        );
    }
    for (written, percent) in [
        ("0", 0),
        ("40", 40),
        ("100", 100),
        ("40%", 40),
        ("40 %", 40),
    ] {
        let ChatCommand::Volume(volume) = well(&format!("!volume {written}")) else {
            panic!("a volume expected");
        };
        assert_eq!(volume.get(), percent);
    }
    for wrong in ["", "101", "-5", "fort", "%"] {
        assert_eq!(
            fault(&format!("!volume {wrong}")),
            CommandFault::Volume,
            "{wrong}"
        );
    }
}

#[test]
fn f514_the_case_does_not_matter() {
    assert_eq!(well("!PAUSE"), ChatCommand::Pause);
    assert_eq!(well("!Volume 40"), well("!volume 40"));
}

#[test]
fn f514_an_unknown_word_is_an_ordinary_message() {
    for draft in [
        "",
        "!",
        "!!!",
        "!bonjour",
        "!playlist",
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
        complete("!v  40", CommandWord::Volume),
        ("!volume 40".to_owned(), 8)
    );
}
