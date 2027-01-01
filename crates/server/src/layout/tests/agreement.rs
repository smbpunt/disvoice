//! What is asked before a change of the channels (F609, F614, X212): each case,
//! what it does not ask, and agreements that no longer say what it would do.

use disvoice_protocol::{KeepChange, Kept, Retention, ViewChange};

use super::*;

/// Channels that open, and roles that see them before and after.
type Opened = Vec<(u64, Vec<u64>, Vec<u64>)>;

fn ids(roles: &RoleIds) -> Vec<u64> {
    roles.as_slice().iter().map(|role| role.get()).collect()
}

fn opened(kind: &ImpactKind) -> Opened {
    let ImpactKind::Channels { opened, .. } = kind else {
        panic!("{kind:?}");
    };
    let told = opened.channels.as_slice();
    assert_eq!(opened.total as usize, told.len());
    let seen = |change: &ViewChange| {
        let (before, after) = (ids(&change.before), ids(&change.after));
        (change.channel_id.get(), before, after)
    };
    told.iter().map(seen).collect()
}

fn shortened(kind: &ImpactKind) -> Vec<KeepChange> {
    let ImpactKind::Channels { shortened, .. } = kind else {
        panic!("{kind:?}");
    };
    assert_eq!(
        shortened.total as usize,
        shortened.channels.as_slice().len()
    );
    shortened.channels.as_slice().to_vec()
}

fn of_category(category: u64, value: SettingValue) -> LayoutEdit {
    LayoutEdit::SetSetting {
        scope: SettingsScope::Category {
            category_id: cat(category),
        },
        value,
    }
}

fn of_channel(channel: u64, value: SettingValue) -> LayoutEdit {
    LayoutEdit::SetSetting {
        scope: SettingsScope::Channel {
            channel_id: chan(channel),
        },
        value,
    }
}

fn given_back(scope: SettingsScope) -> [LayoutEdit; 2] {
    let key = SettingKey::Allowed { action: VIEW };
    [
        LayoutEdit::ResetSetting { scope, key },
        LayoutEdit::ResetSettings { scope },
    ]
}

/// The server of [`Server`], where each channel that follows is shown to one
/// more role by what its name says.
fn closed_server() -> Server {
    let mut server = Server::new();
    let mut layout = server.store.layout().unwrap();
    // Category 1 for the managers alone, and the server for the members.
    layout.categories[0].own = lists(&[(VIEW, &[server.role.get()])]);
    server.store.save_categories(&layout.categories).unwrap();
    server.set_own(3, lists(&[(VIEW, &[server.role.get()])]));
    server
}

/// F609: moved, taken out, left by its category, shown by the list of its
/// category or of the server, given back to them: each says which channel opens
/// and to whom, and goes through once agreed to.
#[test]
fn each_way_to_open_a_channel_is_asked_first() {
    let role = closed_server().role.get();
    // In the order of the roles.
    let (managers, members) = (vec![role], vec![MEMBER, role]);
    let everyone = vec![MEMBER, EVERYONE, role];
    let scope = |channel| SettingsScope::Channel {
        channel_id: chan(channel),
    };
    let category = |category| SettingsScope::Category {
        category_id: cat(category),
    };
    let second = || vec![(2, managers.clone(), members.clone())];
    let third = || vec![(3, managers.clone(), members.clone())];
    let shown = of_category(1, listed(VIEW, &[MEMBER]));
    let to_all = of_server(listed(VIEW, &[EVERYONE]));
    let [one, all] = given_back(category(1));
    let cases: Vec<(LayoutEdit, Opened)> = vec![
        (
            moved(2, Some(2)),
            vec![(2, managers.clone(), everyone.clone())],
        ),
        (moved(2, None), second()),
        // Channel 3 keeps a list of its own, and is never there.
        (deleted(1), second()),
        (shown, second()),
        (one, second()),
        (all, second()),
        // Channel 1 alone follows the server.
        (to_all, vec![(1, members.clone(), everyone)]),
    ];
    for (edit, expected) in cases {
        let mut server = closed_server();
        let kind = server.agrees(server.admin, edit.clone());
        assert_eq!(opened(&kind), expected, "{edit:?}");
        assert!(shortened(&kind).is_empty(), "{edit:?}");
    }
    // X212: a list of its own given back, alone or with all the rest.
    for edit in given_back(scope(3)) {
        let mut server = closed_server();
        server.ask(server.admin, moved(3, None)).unwrap();
        let kind = server.agrees(server.admin, edit);
        assert_eq!(opened(&kind), third());
    }
}

/// F609: choosing the roles of one channel asks nothing, nor does anything that
/// shows a channel to nobody more.
#[test]
fn what_opens_nothing_unseen_is_not_asked() {
    let mut server = closed_server();
    let admin = server.admin;
    for edit in [
        of_channel(3, listed(VIEW, &[EVERYONE])),
        of_category(1, listed(ChannelAction::Share, &[EVERYONE])),
        of_server(listed(ChannelAction::Write, &[EVERYONE])),
        of_category(2, listed(VIEW, &[MEMBER])),
        LayoutEdit::MoveCategory {
            category_id: cat(2),
            position: Position(0),
        },
        moved(1, Some(1)),
        create("nouveau", Some(2)),
    ] {
        assert_eq!(server.ask(admin, edit.clone()), Ok(()), "{edit:?}");
    }
    // An agreement to nothing is no error: what it was about is gone.
    let old = Some(ImpactId::from_bytes([1; 32]));
    assert_eq!(server.ask_with(admin, deleted(2), old), Ok(()));
}

/// Files and messages.
fn kept(keep_files: Retention, keep_messages: Retention) -> Kept {
    Kept {
        keep_files,
        keep_messages,
    }
}

const FOREVER: Retention = Retention::Forever;
const MONTH: Retention = Retention::Days30;
const WEEK: Retention = Retention::Days7;

/// F614: every change that shortens how long a channel is kept, whatever it
/// touches; a channel that has its own duration is not there.
#[test]
fn each_way_to_keep_for_less_time_is_asked_first() {
    // The server keeps the files a month; category 2 all of it for a week, where
    // channel 6 has its own durations.
    let server = || {
        let mut server = Server::new();
        let admin = server.admin;
        server.ask(admin, create("c6", Some(2))).unwrap();
        let mut layout = server.store.layout().unwrap();
        layout.defaults.keep_files = MONTH;
        layout.categories[1].own.keep_files = Inherited::Own(WEEK);
        layout.categories[1].own.keep_messages = Inherited::Own(WEEK);
        server.store.save_defaults(&layout.defaults).unwrap();
        server.store.save_categories(&layout.categories).unwrap();
        let own = OwnSettings {
            keep_files: Inherited::Own(FOREVER),
            keep_messages: Inherited::Own(Retention::Days365),
            ..lists(&[(VIEW, &[EVERYONE])])
        };
        server.set_own(6, own);
        for channel in [1, 2] {
            server.set_own(channel, lists(&[(VIEW, &[MEMBER])]));
        }
        server
    };
    let (usual, week) = (kept(MONTH, FOREVER), kept(WEEK, WEEK));
    let files = |keep_files| SettingValue::KeepFiles { keep_files };
    let messages = SettingValue::KeepMessages {
        keep_messages: MONTH,
    };
    let (channel, of_six) = (
        SettingsScope::Channel {
            channel_id: chan(6),
        },
        kept(FOREVER, Retention::Days365),
    );
    let one = |id, before, after| vec![(id, before, after)];
    let all = |after| (1..=3).map(|id| (id, usual, after)).collect::<Vec<_>>();
    let mut of_server_files = all(kept(WEEK, FOREVER));
    of_server_files.push((5, usual, kept(WEEK, FOREVER)));
    let cases = [
        (moved(1, Some(2)), one(1, usual, week)),
        (
            of_channel(1, messages.clone()),
            one(1, usual, kept(MONTH, MONTH)),
        ),
        (of_server(files(WEEK)), of_server_files),
        (
            of_category(1, files(WEEK)),
            all(kept(WEEK, FOREVER)).split_off(1),
        ),
        (
            LayoutEdit::ResetSetting {
                scope: channel,
                key: SettingKey::KeepMessages,
            },
            one(6, of_six, kept(FOREVER, WEEK)),
        ),
        (
            LayoutEdit::ResetSettings { scope: channel },
            one(6, of_six, week),
        ),
    ];
    for (edit, expected) in cases {
        let mut server = server();
        let kind = server.agrees(server.admin, edit.clone());
        let found = shortened(&kind).into_iter();
        let found = found.map(|change| (change.channel_id.get(), change.before, change.after));
        assert_eq!(found.collect::<Vec<_>>(), expected, "{edit:?}");
    }
    // Longer, or the same, asks nothing.
    let mut server = server();
    for edit in [
        of_category(2, files(MONTH)),
        of_server(files(FOREVER)),
        of_server(files(FOREVER)),
    ] {
        assert_eq!(server.ask(server.admin, edit.clone()), Ok(()), "{edit:?}");
    }
}

/// A category kept longer than the server: left or deleted, its channels are
/// kept for less time (F614). Whoever only manages the channels is asked too
/// (X211), with the durations and no role.
#[test]
fn leaving_a_category_that_keeps_longer_is_asked_to_a_manager_too() {
    for edit in [moved(2, None), deleted(1)] {
        let mut server = Server::new();
        let mut layout = server.store.layout().unwrap();
        layout.defaults.keep_messages = WEEK;
        layout.categories[0].own.keep_messages = Inherited::Own(FOREVER);
        server.store.save_defaults(&layout.defaults).unwrap();
        server.store.save_categories(&layout.categories).unwrap();
        server.set_own(3, {
            let mut own = lists(&[(VIEW, &[MEMBER])]);
            own.keep_messages = Inherited::Own(MONTH);
            own
        });
        let kind = server.agrees(server.manager, edit);
        let change = KeepChange {
            channel_id: chan(2),
            before: kept(FOREVER, FOREVER),
            after: kept(FOREVER, WEEK),
        };
        assert_eq!(shortened(&kind), [change]);
        assert!(opened(&kind).is_empty());
        let told = serde_json::to_string(&kind).unwrap();
        assert!(
            !told.contains("role") && !told.contains("before\":["),
            "{told}"
        );
    }
}

/// F599: agreeing to it gives whoever manages the channels nothing more, and
/// the refusal names no role, even where the change shortens too.
#[test]
fn a_manager_who_agrees_still_opens_nothing() {
    let mut server = closed_server();
    let mut layout = server.store.layout().unwrap();
    layout.defaults.keep_files = WEEK;
    layout.categories[0].own.keep_files = Inherited::Own(FOREVER);
    server.store.save_defaults(&layout.defaults).unwrap();
    server.store.save_categories(&layout.categories).unwrap();
    // Channel 3, with its own list, only follows how long it is kept.
    for (edit, shorter) in [(moved(2, None), 1), (deleted(1), 2)] {
        let asked = server.ask(server.admin, edit.clone());
        let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
            panic!("{asked:?}");
        };
        assert_eq!(opened(&impact.kind).len(), 1);
        assert_eq!(shortened(&impact.kind).len(), shorter);
        for confirmed in [None, Some(impact.id)] {
            let refused = server.ask_with(server.manager, edit.clone(), confirmed);
            assert_eq!(refused, Err(ErrorCode::ChannelWouldOpen), "{edit:?}");
        }
    }
}

/// F609: an agreement is worth what it was given to. A list, a parent or a
/// duration changed since: asked again, with what it would do now.
#[test]
fn an_agreement_to_something_else_is_asked_again() {
    let edit = of_category(1, listed(VIEW, &[EVERYONE]));
    let asked = |server: &mut Server, confirmed| {
        let asked = server.ask_with(server.admin, edit.clone(), confirmed);
        let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
            panic!("{asked:?}");
        };
        *impact
    };
    let mut server = closed_server();
    let first = asked(&mut server, None);
    assert_eq!(asked(&mut server, None).id, first.id, "nothing changed");
    // Another channel follows the category now.
    let admin = server.admin;
    server.ask(admin, create("c6", Some(1))).unwrap();
    let second = asked(&mut server, Some(first.id));
    assert_ne!(second.id, first.id);
    assert_eq!(opened(&second.kind).len(), 2);
    // The same channels, but seen by someone else today.
    server
        .ask(admin, of_category(1, listed(VIEW, &[])))
        .unwrap();
    let third = asked(&mut server, Some(second.id));
    assert_ne!(third.id, second.id);
    assert_eq!(opened(&third.kind)[0].1, Vec::<u64>::new());
    // Neither the order of the channels nor that of the roles is in it.
    server.ask(admin, moved(4, Some(2))).unwrap();
    let position = Position(1);
    let (channel_id, category_id) = (chan(2), Some(cat(1)));
    let reordered = LayoutEdit::MoveChannel {
        channel_id,
        category_id,
        position,
    };
    server.ask(admin, reordered).unwrap();
    assert_eq!(asked(&mut server, None).id, third.id);
    assert_eq!(server.ask_with(admin, edit.clone(), Some(third.id)), Ok(()));
}

/// More channels than an impact lists: all of them are agreed to.
#[test]
fn the_channels_beyond_those_listed_are_agreed_to_as_well() {
    let mut server = closed_server();
    let admin = server.admin;
    for n in 0..60 {
        let name = format!("n{n}");
        server.ask(admin, create(&name, Some(1))).unwrap();
    }
    let edit = of_category(1, listed(VIEW, &[MEMBER]));
    let asked = |server: &mut Server, confirmed| {
        let asked = server.ask_with(admin, edit.clone(), confirmed);
        let Err(ErrorCode::ConfirmationRequired { impact }) = asked else {
            panic!("{asked:?}");
        };
        let ImpactKind::Channels { opened, .. } = impact.kind else {
            panic!("{impact:?}");
        };
        (impact.id, opened)
    };
    let (id, opened) = asked(&mut server, None);
    assert_eq!((opened.channels.as_slice().len(), opened.total), (50, 61));
    // The last one, which is not listed, no longer follows.
    let last = server.store.layout().unwrap().channels.len() as u64;
    server.set_own(last, lists(&[(VIEW, &[])]));
    let (now, opened) = asked(&mut server, Some(id));
    assert_ne!(now, id);
    assert_eq!(opened.total, 60);
}
