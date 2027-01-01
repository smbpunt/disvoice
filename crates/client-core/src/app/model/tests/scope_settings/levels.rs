//! Each setting at each level (F611), and the words of the panel (F612): where
//! a value comes from, what gives it back, what is counted and named.

use super::*;

/// F611: each of the fifteen settings, at each level: another value is sent as
/// its own for that place; the arrow and the first choice give it back.
#[test]
fn each_setting_is_set_and_given_back_at_each_level() {
    for scope in levels() {
        let above = scope != SettingsScope::Server;
        let mut harness = opened(scope, &all_set(above));
        let mut keys = Vec::new();
        for (at, action) in ChannelAction::ALL.into_iter().enumerate() {
            let key = SettingKey::Allowed { action };
            let view = who(&mut harness).swap_remove(at);
            let rows = boxes(&mut harness, at);
            let names: Vec<&str> = rows.iter().map(|row| row.label.as_str()).collect();
            let roles = ["Aide", "Modérateur", "Membre", "Tout le monde"];
            assert_eq!(names[usize::from(above)..], roles, "{key:?}");
            if above {
                assert_eq!(sent(&press(&mut harness, &rows[0])), reset(scope, key));
            }
            gives_back(&mut harness, &view.origin, above.then(|| reset(scope, key)));
            harness = opened(scope, &all_set(above));
            let rows = boxes(&mut harness, at);
            let roles = ids(&[]);
            let expected = set(scope, SettingValue::Allowed { action, roles });
            let member = rows.iter().find(|row| row.label == "Membre").unwrap();
            assert_eq!(sent(&press(&mut harness, member)), expected);
            keys.push(key);
        }
        let chosen = [
            ("Complet", SettingKey::History),
            ("Désactivée", SettingKey::Formatting),
            ("365 jours", SettingKey::KeepFiles),
            ("toujours", SettingKey::KeepMessages),
            ("96 kbit/s", SettingKey::Bitrate),
        ];
        for (at, (label, key)) in chosen.into_iter().enumerate() {
            let view = others(&mut harness).swap_remove(at);
            match sent(&harness.choose(&view.select, label)) {
                SettingsRequest::SetSetting {
                    scope: to, value, ..
                } => assert_eq!((to, value.key()), (scope, key)),
                other => panic!("{other:?}"),
            }
            if above {
                let first = view.select.options[0].label.clone();
                let given_back = harness.choose(&view.select, &first);
                assert_eq!(sent(&given_back), reset(scope, key));
            }
            gives_back(&mut harness, &view.origin, above.then(|| reset(scope, key)));
            keys.push(key);
        }
        assert_eq!(keys, SettingKey::all().collect::<Vec<_>>());
    }
}

/// The arrow of a value of its own, and what it sends; none on the server.
#[track_caller]
fn gives_back(harness: &mut Harness, origin: &OriginView, expected: Option<SettingsRequest>) {
    let OriginView::Own(back) = origin else {
        panic!("its own, got {origin:?}");
    };
    let request = back
        .as_ref()
        .map(|back| sent(&harness.intent(back.intent.clone())));
    assert_eq!(request, expected);
}

/// F611: a text channel has five lists and no bitrate; a category has the
/// settings of the voice channels even without one.
#[test]
fn a_text_channel_has_no_voice_settings() {
    let mut harness = tab();
    let info = harness.states.servers[&A].channel(channel(ANNONCES));
    let settings = all_own(info.unwrap());
    open(&mut harness, of_channel(ANNONCES));
    answer(&mut harness, of_channel(ANNONCES), &settings);
    assert_eq!(
        (who(&mut harness).len(), others(&mut harness).len()),
        (5, 4)
    );
    let empty = of_category(2);
    let mut harness = opened(empty, &all_from(SettingsScope::Server));
    assert_eq!(
        (who(&mut harness).len(), others(&mut harness).len()),
        (10, 5)
    );
}

/// F612: a followed value says where it is set, whatever is right above; its
/// first choice is ticked, and choosing it again sends nothing. The values are
/// all offered, the same one included: it then becomes its own.
#[test]
fn a_followed_value_says_where_it_comes_from() {
    let server = SettingsScope::Server;
    for (scope, from, origin, first) in [
        (
            of_channel(SALON),
            of_category(JEUX),
            "Jeux",
            "Comme la catégorie",
        ),
        (of_channel(SALON), server, "serveur", "Comme la catégorie"),
        (of_channel(ANNONCES), server, "serveur", "Comme le serveur"),
        (of_category(JEUX), server, "serveur", "Comme le serveur"),
    ] {
        let mut harness = opened(scope, &all_from(from));
        let origin = OriginView::Above(origin.to_owned());
        assert!(who(&mut harness).iter().all(|list| list.origin == origin));
        let rows = boxes(&mut harness, 0);
        assert_eq!(rows[0].label, format!("{first} (Membre +2)"));
        assert!(matches!(rows[0].state, CheckState::On(_)));
        let settings = others(&mut harness);
        assert!(settings.iter().all(|setting| setting.origin == origin));
        let kept = &settings[3].select;
        assert_eq!(kept.value, "30 jours");
        assert_eq!(kept.options[0].label, format!("{first} (30 jours)"));
        let ticked = kept.options.iter().filter(|option| option.chosen);
        assert_eq!(ticked.count(), 1);
        assert!(kept.options[0].chosen);
        assert!(harness.choose(kept, &kept.options[0].label).is_empty());
        let keep_messages = Retention::Days30;
        assert_eq!(
            sent(&harness.choose(kept, "30 jours")),
            set(scope, SettingValue::KeepMessages { keep_messages })
        );
        let view = content(&harness);
        assert!(view.reset.is_none(), "nothing to give back");
        assert!(view.panes.iter().all(|pane| pane.own.is_none()));
    }
}

/// F612: each part says how many values are its own, and one button gives them
/// all back; the server, which follows nothing, has neither.
#[test]
fn the_values_of_its_own_are_counted_and_given_back() {
    for (scope, label) in [
        (of_channel(SALON), "Tout reprendre de la catégorie"),
        (of_channel(DISCUSSION), "Tout reprendre de la catégorie"),
        (of_channel(ANNONCES), "Tout reprendre du serveur"),
        (of_category(JEUX), "Tout reprendre du serveur"),
    ] {
        let mut settings = all_from(SettingsScope::Server);
        let view = ChannelAction::View;
        list(&mut settings, view, own(ids(&[]), Some(ids(&[MEMBER]))));
        settings.history = own(HistoryMode::Full, Some(HistoryMode::SinceJoin));
        settings.bitrate = Some(own(kbps(96), Some(kbps(64))));
        let mut harness = opened(scope, &settings);
        let content = content(&harness);
        let panes = content
            .panes
            .each_ref()
            .map(|pane| (pane.label.as_str(), pane.own, pane.shown));
        assert_eq!(
            panes,
            [
                ("Qui peut ?", Some(1), true),
                ("Autres réglages", Some(2), false)
            ]
        );
        let reset = content.reset.expect("something to give back");
        assert_eq!(reset.label, label);
        let confirmed = None;
        assert_eq!(
            sent(&harness.intent(reset.intent)),
            SettingsRequest::ResetSettings { scope, confirmed }
        );
    }
    let harness = opened(SettingsScope::Server, &all_set(false));
    let content = content(&harness);
    assert!(content.reset.is_none() && content.panes.iter().all(|pane| pane.own.is_none()));
}

/// F612: a category and the server say which channels do not follow them.
#[test]
fn the_exceptions_are_named_or_counted() {
    let exceptions = [
        (SettingExceptions::None, [None, None]),
        (
            SettingExceptions::One {
                channel_id: channel(SALON),
            },
            [Some("Sauf salon"), Some("Except salon")],
        ),
        (
            SettingExceptions::One {
                channel_id: channel(99),
            },
            [Some("Sauf un canal"), Some("Except a channel")],
        ),
        (
            SettingExceptions::Several { count: 3 },
            [Some("Sauf 3 canaux"), Some("Except 3 channels")],
        ),
    ];
    for (exceptions, words) in exceptions {
        for scope in [SettingsScope::Server, of_category(JEUX)] {
            let mut settings = all_set(false);
            settings.history.exceptions = exceptions;
            let mut roles = own(ids(&[]), None);
            roles.exceptions = exceptions;
            list(&mut settings, ChannelAction::View, roles);
            for (language, said) in [LanguageChoice::Fr, LanguageChoice::En].iter().zip(words) {
                let mut harness = opened_in(*language, scope, &settings);
                assert_eq!(who(&mut harness)[0].except.as_deref(), said);
                assert_eq!(who(&mut harness)[1].except, None);
                assert_eq!(others(&mut harness)[0].except.as_deref(), said);
            }
        }
    }
}

/// F612: the same panel in English.
#[test]
fn the_panel_in_english() {
    let mut settings = all_from(SettingsScope::Server);
    settings.history = own(HistoryMode::Full, Some(HistoryMode::SinceJoin));
    let mut harness = opened_in(LanguageChoice::En, of_channel(SALON), &settings);
    let content = content(&harness);
    let labels = content.panes.each_ref().map(|pane| pane.label.as_str());
    assert_eq!(labels, ["Who can?", "Other settings"]);
    let reset = content.reset.unwrap().label;
    assert_eq!(reset, "Go back to the category for everything");
    let first = boxes(&mut harness, 1);
    assert_eq!(first[0].label, "Same as the category (Membre +2)");
    let held = CheckState::Held("also has the rights of Membre".to_owned());
    assert_eq!(first[1].state, held);
    let lists = who(&mut harness);
    assert_eq!(lists[1].list.title, "Write");
    assert_eq!(lists[1].origin, OriginView::Above("server".to_owned()));
    let all = panel(&harness).channels.all.unwrap();
    assert_eq!(
        (all.name.as_str(), all.gear.hint.as_str()),
        ("All channels", "Settings of all channels")
    );
}

/// No screen says « hérite » (§ 2 of the spec).
#[test]
fn nothing_is_inherited_on_screen() {
    for scope in levels() {
        let mut harness = opened(scope, &all_set(scope != SettingsScope::Server));
        boxes(&mut harness, 0);
        let mut words = format!("{:?}", shown(&harness));
        others(&mut harness);
        words.push_str(&format!("{:?}", shown(&harness)));
        assert!(!words.to_lowercase().contains("hérit"), "{words}");
    }
}
