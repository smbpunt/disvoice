//! The settings of the server, of a category and of a channel really laid out
//! by GPUI (F576, F604, F612), in a window that is never on screen: nothing cut
//! at any width, greyed or not, and everything reached by the keyboard.

use disvoice_client_core::app::{
    ActionView, AdminChannelIntent, AdminIntent, AllowedView, CheckListView, CheckRowView,
    CheckState, FollowedSelectView, Intent, NamedColor, OriginView, OtherSettingsView, PaneTabView,
    PaneView, ScopeContentView, ScopeSettingsView, SelectId, SelectOptionView, SelectView,
    SettingsPane, SettingsScope, WhoView,
};
use gpui::{TestAppContext, px};

use super::admin_channels::{
    LONG, Rig, WIDTHS, applied, bounds, of_category, of_channel, page, view, within,
};
use super::admin_parts::{NARROW, all_within, click, pressed, walk};
use crate::views::admin_panel::{Place, place};

/// A value of its own, or one that comes from above.
fn origin(own: bool, intent: Intent) -> OriginView {
    match own {
        true => OriginView::Own(Some(ActionView {
            label: LONG.into(),
            intent,
        })),
        false => OriginView::Above(LONG.into()),
    }
}

fn followed(title: &str, own: bool) -> FollowedSelectView {
    let option = |label: &str, chosen| SelectOptionView {
        label: label.into(),
        chosen,
        intent: Ok(pressed(label)),
    };
    FollowedSelectView {
        select: SelectView {
            id: SelectId::new(title.to_owned()),
            title: title.into(),
            value: LONG.into(),
            options: vec![option(LONG, !own), option("toujours", own)],
            open: None,
        },
        origin: origin(own, pressed(&format!("back-{title}"))),
        except: Some(format!("Sauf {LONG}")),
    }
}

/// A list, its roles unfolded if it is the one of « Écrire ».
fn allowed(name: &'static str, own: bool) -> AllowedView {
    let row = |label: &str, state| CheckRowView {
        label: label.into(),
        color: Some(NamedColor::Blue),
        state,
    };
    let rows = || {
        vec![
            row("as", CheckState::On(pressed("as"))),
            row("raid", CheckState::Held(LONG.into())),
            row("membre", CheckState::Off(pressed("membre"))),
        ]
    };
    AllowedView {
        list: CheckListView {
            id: SelectId::new(name),
            title: LONG.into(),
            value: LONG.into(),
            rows: (name == "write").then(rows),
        },
        origin: origin(own, pressed(&format!("back-{name}"))),
        except: Some(format!("Sauf {LONG}")),
    }
}

/// The settings of a place, on this part.
pub(super) fn settings(scope: SettingsScope, pane: SettingsPane) -> ScopeSettingsView {
    let tab = |of, label: &str| PaneTabView {
        pane: of,
        label: label.into(),
        own: Some(2),
        shown: pane == of,
    };
    let shown = match pane {
        SettingsPane::Who => PaneView::Who(WhoView {
            everywhere: vec![allowed("view", true), allowed("write", false)],
            voice_title: "Vocal".into(),
            voice: vec![allowed("speak", false)],
            note: LONG.into(),
        }),
        SettingsPane::Others => PaneView::Others(Box::new(OtherSettingsView {
            history: followed("Historique", true),
            formatting: followed("Mise en forme", false),
            keep_files: followed("Fichiers gardés", false),
            keep_messages: followed("Messages gardés", true),
            keep_hint: LONG.into(),
            bitrate: Some(followed("Débit", true)),
        })),
    };
    ScopeSettingsView {
        scope,
        name: LONG.into(),
        place: format!("Canal vocal · {LONG}"),
        content: Ok(ScopeContentView {
            reset: Some(ActionView {
                label: "Tout reprendre de la catégorie".into(),
                intent: pressed("all"),
            }),
            panes: [
                tab(SettingsPane::Who, "Qui peut ?"),
                tab(SettingsPane::Others, "Autres réglages"),
            ],
            pane: shown,
        }),
    }
}

/// The page with these settings open.
fn open(cx: &mut TestAppContext, width: f32, scope: SettingsScope, pane: SettingsPane) -> Rig<'_> {
    let mut shown = view(true);
    shown.settings = Some(settings(scope, pane));
    page(cx, width, shown)
}

const PANES: [SettingsPane; 2] = [SettingsPane::Who, SettingsPane::Others];

/// F576, F612: at each width and for each place, both parts stay whole in the
/// panel, however long the names; the panel is where it was for a channel.
#[gpui::test]
fn the_two_parts_fit_at_any_width(cx: &mut TestAppContext) {
    for width in WIDTHS {
        for scope in [SettingsScope::Server, of_category(), of_channel(2)] {
            for pane in PANES {
                let mut cx = cx.clone();
                let (_, cx) = open(&mut cx, width, scope, pane);
                let t = applied(cx);
                let panel = bounds(cx, "settings");
                assert_eq!(panel.right(), px(width) - t.space.md, "{width}");
                let expected = match place(px(width), &t) {
                    Place::Beside(expected) | Place::Over(expected) => expected,
                };
                assert!((panel.size.width - expected).abs() < px(1.), "{panel:?}");
                for name in [
                    "close-settings",
                    "give-all-back",
                    "pane-who",
                    "pane-others",
                    "setting",
                    "except",
                    "give-back",
                ] {
                    within(bounds(cx, name), panel, name);
                }
                let (who, others) = (bounds(cx, "pane-who"), bounds(cx, "pane-others"));
                assert_eq!(who.top(), others.top(), "side by side");
                let (back, setting) = (bounds(cx, "give-back"), bounds(cx, "setting"));
                assert!(back.size.width >= px(20.), "{back:?}");
                assert!(setting.size.height > px(0.));
            }
        }
    }
}

fn folds(name: &'static str) -> Intent {
    allowed(name, false).list.fold()
}

/// F604, F612: Tab walks the panel from top to bottom: the cross, what gives
/// everything back, the two parts, then each list, its arrow if its value is
/// its own, and its boxes.
#[gpui::test]
fn the_keyboard_reaches_every_list(cx: &mut TestAppContext) {
    let mut rig = open(cx, NARROW, of_channel(2), SettingsPane::Who);
    let said = panel_only(walk(&mut rig));
    let expected = [
        vec![
            pressed("all"),
            shows(SettingsPane::Who),
            shows(SettingsPane::Others),
        ],
        vec![pressed("back-view"), folds("view"), folds("write")],
        vec![pressed("as"), pressed("membre"), folds("speak")],
    ];
    assert_eq!(said, expected.concat());
}

fn shows(pane: SettingsPane) -> Intent {
    Intent::Admin(AdminIntent::Channels(AdminChannelIntent::ShowPane(pane)))
}

/// What the stops of Tab in the settings sent, without those of the list.
fn panel_only(said: Vec<Intent>) -> Vec<Intent> {
    let close = Intent::Admin(AdminIntent::Channels(AdminChannelIntent::CloseSettings));
    let cross = said.iter().rposition(|intent| *intent == close);
    said[cross.expect("the cross") + 1..].to_vec()
}

/// F612: so are the dropdowns, each after the arrow of its value.
#[gpui::test]
fn the_keyboard_reaches_every_dropdown(cx: &mut TestAppContext) {
    let mut rig = open(cx, NARROW, of_category(), SettingsPane::Others);
    let said = panel_only(walk(&mut rig));
    let arrow = |title: &str| pressed(&format!("back-{title}"));
    let list = |title: &str, own| followed(title, own).select.opening().unwrap();
    let expected = [
        arrow("Historique"),
        list("Historique", true),
        list("Mise en forme", false),
        list("Fichiers gardés", false),
        arrow("Messages gardés"),
        list("Messages gardés", true),
        arrow("Débit"),
        list("Débit", true),
    ];
    assert_eq!(said[3..], expected);
}

/// F612: the mouse does the same.
#[gpui::test]
fn the_mouse_gives_back_and_changes_part(cx: &mut TestAppContext) {
    let mut rig = open(cx, NARROW, of_channel(2), SettingsPane::Who);
    assert_eq!(click(&mut rig, "give-all-back"), [pressed("all")]);
    assert_eq!(
        click(&mut rig, "pane-others"),
        [shows(SettingsPane::Others)]
    );
    assert_eq!(click(&mut rig, "give-back"), [pressed("back-view")]);
    assert_eq!(click(&mut rig, "check-list-view"), [folds("view")]);
}

/// The settings being read, or that could not be: the reason is in the panel,
/// which still closes.
#[gpui::test]
fn settings_that_are_not_read(cx: &mut TestAppContext) {
    let mut unread = settings(of_channel(2), SettingsPane::Who);
    unread.content = Err(LONG.into());
    let mut shown = view(true);
    shown.settings = Some(unread);
    let mut rig = page(cx, NARROW, shown);
    all_within(rig.1, &["close-settings"]);
    assert!(rig.1.debug_bounds("pane-who").is_none());
    assert_eq!(click(&mut rig, "close-settings").len(), 1);
}

/// F583: its dropdowns are painted after the rest, and GPUI refuses one such
/// layer inside another.
#[test]
fn the_settings_are_in_no_deferred_layer() {
    for drawn in [
        include_str!("../admin_settings.rs"),
        include_str!("../admin_panel.rs"),
    ] {
        for layer in ["deferred", "floating"] {
            assert!(!drawn.contains(layer), "{layer}");
        }
    }
}
