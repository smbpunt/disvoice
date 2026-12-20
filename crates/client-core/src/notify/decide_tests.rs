use disvoice_protocol::{ChannelId, Status};

use super::*;
use crate::desktop::QuietMode;
use crate::notify::level::{Levels, PlaceKind, ServerLevels};

/// The kinds of message of the table (F341).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A message of a conversation that calls nobody.
    Direct,
    /// A message of a conversation that mentions me.
    DirectMention,
    /// A reply to me in a conversation.
    DirectReply,
    /// `@nickname` in a channel.
    Mention,
    /// `@all` in a channel.
    Everyone,
    /// A reply to me in a channel.
    Reply,
    /// An ordinary message of a channel.
    Ordinary,
}

const KINDS: [Kind; 7] = [
    Kind::Direct,
    Kind::DirectMention,
    Kind::DirectReply,
    Kind::Mention,
    Kind::Everyone,
    Kind::Reply,
    Kind::Ordinary,
];

impl Kind {
    fn place(self) -> MessagePlace {
        match self {
            Kind::Direct | Kind::DirectMention | Kind::DirectReply => MessagePlace::Conversation,
            Kind::Mention | Kind::Everyone | Kind::Reply | Kind::Ordinary => MessagePlace::Channel,
        }
    }

    fn calls(self) -> Calls {
        let none = Calls::default();
        match self {
            Kind::Direct | Kind::Ordinary => none,
            Kind::DirectMention | Kind::Mention => Calls { me: true, ..none },
            Kind::Everyone => Calls {
                everyone: true,
                ..none
            },
            Kind::DirectReply | Kind::Reply => Calls {
                reply: true,
                ..none
            },
        }
    }
}

/// Where the level of the place comes from: set on it, or inherited from
/// a server set to this level.
#[derive(Debug, Clone, Copy)]
enum Source {
    Own(Level),
    Inherited(Level),
}

fn sources() -> Vec<Source> {
    Level::ALL
        .into_iter()
        .map(Source::Own)
        .chain(Level::ALL.into_iter().map(Source::Inherited))
        .collect()
}

fn place() -> ChannelId {
    ChannelId::new(7).unwrap_or_else(|error| panic!("{error}"))
}

/// The level of the place, through the inheritance of `Levels`.
fn level_of(kind: Kind, source: Source) -> Level {
    let kind = match kind.place() {
        MessagePlace::Channel => PlaceKind::Channel,
        MessagePlace::Conversation => PlaceKind::Conversation,
    };
    let mut set = ServerLevels::default();
    match source {
        Source::Own(level) => {
            set.of_kind_mut(kind).insert(place(), level);
        }
        Source::Inherited(level) => set.server = Some(level),
    }
    Levels::new(Some(&set), Level::Mentions).place(place(), kind)
}

/// The level the specification gives (F342): a conversation without a
/// setting is "All", unless its server is "Nothing".
fn spec_level(kind: Kind, source: Source) -> Level {
    match (source, kind.place()) {
        (Source::Own(level), _) | (Source::Inherited(level), MessagePlace::Channel) => level,
        (Source::Inherited(Level::Nothing), MessagePlace::Conversation) => Level::Nothing,
        (Source::Inherited(_), MessagePlace::Conversation) => Level::All,
    }
}

fn settings_cases() -> Vec<Settings> {
    let mut cases = Vec::new();
    for system in [Switch::On, Switch::Off] {
        for everyone in [Switch::On, Switch::Off] {
            for replies in [ReplyNotice::On, ReplyNotice::Off] {
                for quiet_sounds in [Switch::On, Switch::Off] {
                    cases.push(Settings {
                        system,
                        everyone,
                        replies,
                        quiet_sounds,
                    });
                }
            }
        }
    }
    cases
}

/// What a message meets, besides its kind and level.
#[derive(Debug, Clone, Copy)]
struct Context {
    sight: Sight,
    status: Status,
    author: Author,
    quiet: QuietMode,
    settings: Settings,
}

/// The specification, read as a list: which messages warn me (F341,
/// F343), when nothing does (F344), what the notification needs, which
/// sound plays (F360), when the system's "Do not disturb" mutes it (F344).
fn expected(kind: Kind, level: Level, context: Context) -> Decision {
    let Context {
        sight,
        status,
        author,
        quiet,
        settings,
    } = context;
    let in_view = sight.foreground && sight.displayed;
    let blocked_here = author == Author::Blocked && kind.place() == MessagePlace::Conversation;
    if author == Author::Me || in_view || blocked_here || level == Level::Nothing {
        return Decision::default();
    }
    let reply_counts = settings.replies == ReplyNotice::On;
    // "Notify me for @all" stops the notification, never the sound.
    let calls_me = |everyone_counts: bool| match kind {
        Kind::DirectMention | Kind::Mention => true,
        Kind::DirectReply | Kind::Reply => reply_counts,
        Kind::Everyone => everyone_counts,
        Kind::Direct | Kind::Ordinary => false,
    };
    let heard = calls_me(true);
    let shown = calls_me(settings.everyone == Switch::On);
    let cue = if kind.place() == MessagePlace::Conversation {
        CueKind::DirectMessage
    } else if heard {
        CueKind::Mention
    } else {
        CueKind::Message
    };
    // The system's mode mutes the sound alone; the notification goes to
    // the system, which holds it back.
    let muted = quiet == QuietMode::Active && settings.quiet_sounds == Switch::On;
    Decision {
        notify: (level == Level::All || shown)
            && settings.system == Switch::On
            && status != Status::DoNotDisturb,
        cue: (!muted && (level == Level::All || heard)).then_some(cue),
    }
}

const STATUSES: [Status; 4] = [
    Status::Online,
    Status::Away,
    Status::DoNotDisturb,
    Status::Invisible,
];

/// The whole table: kind of message × level, inherited or not × window
/// and place displayed × status × author (blocked or not) × the system's
/// "Do not disturb" mode × the boxes.
#[test]
fn the_whole_table_follows_the_specification() {
    let mut cases = 0;
    for kind in KINDS {
        for source in sources() {
            let level = level_of(kind, source);
            assert_eq!(level, spec_level(kind, source), "{kind:?} {source:?}");
            for (foreground, displayed) in
                [(true, true), (true, false), (false, true), (false, false)]
            {
                let sight = Sight {
                    foreground,
                    displayed,
                };
                for status in STATUSES {
                    for author in [Author::Other, Author::Blocked] {
                        for quiet in [QuietMode::Inactive, QuietMode::Active] {
                            for settings in settings_cases() {
                                let incoming = Incoming {
                                    place: kind.place(),
                                    author,
                                    calls: kind.calls(),
                                    level,
                                    sight,
                                    status,
                                    quiet,
                                    settings,
                                };
                                let context = Context {
                                    sight,
                                    status,
                                    author,
                                    quiet,
                                    settings,
                                };
                                assert_eq!(
                                    decide(&incoming),
                                    expected(kind, level, context),
                                    "{incoming:?}"
                                );
                                cases += 1;
                            }
                        }
                    }
                }
            }
        }
    }
    assert_eq!(cases, 7 * 6 * 4 * 4 * 2 * 2 * 16);
}

fn incoming(kind: Kind) -> Incoming {
    Incoming {
        place: kind.place(),
        author: Author::Other,
        calls: kind.calls(),
        level: Level::Mentions,
        sight: Sight {
            foreground: false,
            displayed: false,
        },
        status: Status::Online,
        quiet: QuietMode::Inactive,
        settings: Settings {
            system: Switch::On,
            everyone: Switch::On,
            replies: ReplyNotice::On,
            quiet_sounds: Switch::On,
        },
    }
}

/// F341: my own message gives nothing, whatever it says and wherever.
#[test]
fn my_own_message_gives_nothing() {
    for kind in KINDS {
        for level in Level::ALL {
            let mine = Incoming {
                author: Author::Me,
                level,
                ..incoming(kind)
            };
            assert_eq!(decide(&mine), Decision::default(), "{kind:?}");
        }
    }
}

/// F338, F344: a member I blocked who mentions me in a channel warns me
/// as before; in a conversation, nothing.
#[test]
fn a_blocked_member_warns_in_a_channel_only() {
    let channel = Incoming {
        author: Author::Blocked,
        ..incoming(Kind::Mention)
    };
    assert_eq!(
        decide(&channel),
        Decision {
            notify: true,
            cue: Some(CueKind::Mention)
        }
    );
    let conversation = Incoming {
        author: Author::Blocked,
        ..incoming(Kind::DirectMention)
    };
    assert_eq!(decide(&conversation), Decision::default());
}

/// F344, F115: the place displayed in front plays no mention sound; the
/// window behind, or another place, it plays.
#[test]
fn the_place_in_view_is_silent() {
    let shown = Incoming {
        sight: Sight {
            foreground: true,
            displayed: true,
        },
        ..incoming(Kind::Mention)
    };
    assert_eq!(decide(&shown), Decision::default());
    for (foreground, displayed) in [(false, true), (true, false)] {
        let elsewhere = Incoming {
            sight: Sight {
                foreground,
                displayed,
            },
            ..incoming(Kind::Mention)
        };
        assert_eq!(decide(&elsewhere).cue, Some(CueKind::Mention));
    }
}

/// F360: "Direct message" in a conversation, even when it mentions me;
/// "Mention" for a mention or a reply; "Message" in a channel set to
/// "All"; one sound only.
#[test]
fn the_sound_follows_f360() {
    let all = |kind| Incoming {
        level: Level::All,
        ..incoming(kind)
    };
    let cue = |incoming: Incoming| decide(&incoming).cue;
    assert_eq!(cue(all(Kind::DirectMention)), Some(CueKind::DirectMessage));
    assert_eq!(cue(all(Kind::Direct)), Some(CueKind::DirectMessage));
    assert_eq!(cue(all(Kind::Reply)), Some(CueKind::Mention));
    assert_eq!(cue(all(Kind::Mention)), Some(CueKind::Mention));
    assert_eq!(cue(all(Kind::Ordinary)), Some(CueKind::Message));
    assert_eq!(cue(incoming(Kind::Ordinary)), None);
}

/// F344, F349: unticked, "System notifications" stops the notification
/// alone; the sound stays.
#[test]
fn the_system_box_stops_the_notification_only() {
    let off = Incoming {
        settings: Settings {
            system: Switch::Off,
            ..incoming(Kind::Mention).settings
        },
        ..incoming(Kind::Mention)
    };
    assert_eq!(
        decide(&off),
        Decision {
            notify: false,
            cue: Some(CueKind::Mention)
        }
    );
}

/// F344, F349: the system's "Do not disturb" mode, its box ticked, mutes
/// "Direct message", "Mention" and "Message" and leaves the notification
/// to the system; unticked, or the mode off, the sounds play.
#[test]
fn the_system_quiet_mode_mutes_the_message_sounds_only() {
    let all = |kind, quiet, quiet_sounds| Incoming {
        level: Level::All,
        quiet,
        settings: Settings {
            quiet_sounds,
            ..incoming(kind).settings
        },
        ..incoming(kind)
    };
    let cases = [
        (Kind::Direct, CueKind::DirectMessage),
        (Kind::Mention, CueKind::Mention),
        (Kind::Ordinary, CueKind::Message),
    ];
    for (kind, cue) in cases {
        let quiet = decide(&all(kind, QuietMode::Active, Switch::On));
        assert_eq!(quiet.cue, None, "{kind:?}");
        assert!(quiet.notify, "{kind:?}: left to the system");
        for (mode, ticked) in [
            (QuietMode::Active, Switch::Off),
            (QuietMode::Inactive, Switch::On),
            (QuietMode::Inactive, Switch::Off),
        ] {
            assert_eq!(decide(&all(kind, mode, ticked)).cue, Some(cue), "{kind:?}");
        }
    }
}
