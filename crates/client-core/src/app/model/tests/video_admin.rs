//! Videos in the admin menu: right to turn on one's webcam in a channel
//! (F469), limits of the "Server" tab (F470, F472, F473, F475): values of
//! the server shown, one setting changed at a time, refusals said, admins
//! only.

use disvoice_protocol::{
    ChannelKind, ClientMessage, ErrorCode, FrameRate, Role, ServerMessage, ShareDefinition,
    SharePolicy, VideoBitrate, VideoDefinition, VideoEvent, VideoLimits, VideoRequest,
    WebcamBitrate, WebcamDefinition, WebcamsPerChannel,
};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, Intent, SelectIntent, VideoLimit};
use crate::app::view::{AdminView, ModalView, SelectView};
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

const A: ServerId = ServerId(1);

/// Places of the dropdowns of the tab, in order.
const SHARE_DEFINITION: usize = 0;
const SHARE_BITRATE: usize = 2;
const WEBCAM_BITRATE: usize = 4;
const WEBCAMS: usize = 5;

fn menu(role: Role, tab: AdminTab) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Alpha", role);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(tab)));
    harness
}

fn admin_view(harness: &Harness) -> Option<AdminView> {
    match harness.view().modal {
        Some(ModalView::Admin(view)) => Some(*view),
        Some(_) | None => None,
    }
}

fn error(harness: &Harness) -> Option<String> {
    admin_view(harness).expect("administration menu").error
}

/// The six dropdowns of the "Server" tab.
fn selects(harness: &Harness) -> Vec<SelectView> {
    let limits = admin_view(harness).and_then(|view| view.video_limits);
    let groups = limits.expect("limits shown").groups;
    groups.into_iter().flat_map(|group| group.selects).collect()
}

fn values(harness: &Harness) -> Vec<String> {
    selects(harness)
        .into_iter()
        .map(|view| view.value)
        .collect()
}

/// The server announces its limits: another admin or the file.
fn announced(harness: &mut Harness, limits: VideoLimits) {
    let event = VideoEvent::VideoLimitsChanged { limits };
    harness.message(A, ServerMessage::Video(event));
}

/// Opens a dropdown and clicks on this value.
fn choose(harness: &mut Harness, view: &SelectView, label: &str) -> Vec<Command> {
    harness.intent(view.opening().expect("something to choose"));
    let place = view.options.iter().position(|option| option.label == label);
    let place = place.unwrap_or_else(|| panic!("{label} not offered: {view:?}"));
    harness.intent(Intent::Select(SelectIntent::Choose(place)))
}

/// Limits asked by the choice of `label` in the dropdown at `place`.
fn change(harness: &mut Harness, place: usize, label: &str) -> VideoLimits {
    asked(&pick(harness, place, label))
}

fn pick(harness: &mut Harness, place: usize, label: &str) -> Vec<Command> {
    let view = selects(harness).swap_remove(place);
    choose(harness, &view, label)
}

fn asked(commands: &[Command]) -> VideoLimits {
    match commands {
        [
            Command::Request {
                server: A,
                message: ClientMessage::Video(VideoRequest::SetVideoLimits { limits }),
                purpose: Purpose::VideoLimits,
            },
        ] => *limits,
        other => panic!("one request of limits expected, got {other:?}"),
    }
}

fn answered(harness: &mut Harness, result: Result<(), RequestError>) -> Vec<Command> {
    let states = &harness.states;
    harness
        .model
        .request_answered(A, Purpose::VideoLimits, result, states)
}

fn share_kbps(kbps: u32) -> VideoBitrate {
    VideoBitrate::from_kbps(kbps).unwrap()
}

/// Limits all different from the default ones, the two bitrates out of the
/// lists: only the file can set them.
fn from_the_file() -> VideoLimits {
    VideoLimits {
        share_definition: ShareDefinition::new(VideoDefinition::P720).unwrap(),
        share_frame_rate: FrameRate::Fps30,
        share_bitrate: share_kbps(7_300),
        webcam_definition: WebcamDefinition::new(VideoDefinition::P480).unwrap(),
        webcam_bitrate: WebcamBitrate::new(1_234).unwrap(),
        webcams_per_channel: WebcamsPerChannel::new(4).unwrap(),
    }
}

/// F470, F472, F473: the values are those of the server, each ticked in
/// its list, and the lists cover the whole range of the protocol.
#[test]
fn the_limits_of_the_server_are_shown() {
    let harness = menu(Role::Admin, AdminTab::Server);
    assert_eq!(
        values(&harness),
        [
            "1440p",
            "60 images/s",
            "8000 kbit/s",
            "1080p",
            "3000 kbit/s",
            "8"
        ]
    );
    let offered = |view: SelectView| -> Vec<String> {
        assert!(view.options.iter().any(|option| option.chosen), "{view:?}");
        view.options
            .into_iter()
            .map(|option| option.label)
            .collect()
    };
    let lists: Vec<Vec<String>> = selects(&harness).into_iter().map(offered).collect();
    assert_eq!(lists[SHARE_DEFINITION], ["720p", "1080p", "1440p"]);
    assert_eq!(lists[1], ["30 images/s", "60 images/s"]);
    assert_eq!(lists[3], ["480p", "720p", "1080p"]);
    let counts: Vec<String> = (1..=16).map(|count| count.to_string()).collect();
    assert_eq!(lists[WEBCAMS], counts);
    let ends = |place: usize| {
        (
            lists[place].len(),
            &*lists[place][0],
            &**lists[place].last().unwrap(),
        )
    };
    assert_eq!(ends(SHARE_BITRATE), (10, "1000 kbit/s", "20000 kbit/s"));
    assert_eq!(ends(WEBCAM_BITRATE), (9, "500 kbit/s", "6000 kbit/s"));
}

/// F475: a change of the file is shown at once in the open menu; a value
/// out of the list is shown as it is, nothing ticked.
#[test]
fn a_change_of_the_file_is_shown_at_once() {
    let mut harness = menu(Role::Admin, AdminTab::Server);
    announced(&mut harness, from_the_file());
    assert_eq!(
        values(&harness),
        [
            "720p",
            "30 images/s",
            "7300 kbit/s",
            "480p",
            "1234 kbit/s",
            "4"
        ]
    );
    for place in [SHARE_BITRATE, WEBCAM_BITRATE] {
        let view = selects(&harness).swap_remove(place);
        assert!(view.options.iter().all(|option| !option.chosen));
        assert!(view.options.iter().all(|option| option.label != view.value));
    }
}

/// What a choice changes in the limits.
type Change = fn(&mut VideoLimits);

/// F470, F472, F473, F475: each dropdown changes its own limit; the five
/// others go as the server told them, values out of the lists included.
#[test]
fn a_choice_changes_one_limit_only() {
    let start = from_the_file();
    let steps: [(&str, Change); 6] = [
        ("1080p", |to| {
            to.share_definition = ShareDefinition::new(VideoDefinition::P1080).unwrap();
        }),
        ("60 images/s", |to| to.share_frame_rate = FrameRate::Fps60),
        ("20000 kbit/s", |to| to.share_bitrate = share_kbps(20_000)),
        ("1080p", |to| to.webcam_definition = WebcamDefinition::MAX),
        ("500 kbit/s", |to| {
            to.webcam_bitrate = WebcamBitrate::new(500).unwrap();
        }),
        ("16", |to| {
            to.webcams_per_channel = WebcamsPerChannel::new(16).unwrap();
        }),
    ];
    for (place, (label, step)) in steps.into_iter().enumerate() {
        let mut limits = start;
        step(&mut limits);
        let mut harness = menu(Role::Admin, AdminTab::Server);
        announced(&mut harness, start);
        let before = values(&harness);
        assert_eq!(change(&mut harness, place, label), limits, "{place}");
        // The display waits for the server.
        assert_eq!(values(&harness), before);
        announced(&mut harness, limits);
        assert_eq!(values(&harness)[place], label);
    }
}

/// F475: a change made before the answer to the previous one waits for it,
/// and keeps it, even with the menu closed and opened again meanwhile; once
/// all are answered, only what the server says counts.
#[test]
fn two_quick_changes_both_count() {
    let mut harness = menu(Role::Admin, AdminTab::Server);
    let first = change(&mut harness, SHARE_DEFINITION, "720p");
    harness.intent(Intent::Cancel);
    assert_eq!(admin_view(&harness), None);
    harness.intent(Intent::Admin(AdminIntent::Open));
    harness.intent(Intent::Admin(AdminIntent::ShowTab(AdminTab::Server)));
    assert!(pick(&mut harness, WEBCAMS, "4").is_empty());
    assert!(pick(&mut harness, SHARE_BITRATE, "2000 kbit/s").is_empty());

    // The new limits may come after the answer.
    let second = asked(&answered(&mut harness, Ok(())));
    let expected = VideoLimits {
        webcams_per_channel: WebcamsPerChannel::new(4).unwrap(),
        share_bitrate: share_kbps(2_000),
        ..first
    };
    assert_eq!(second, expected);
    assert!(answered(&mut harness, Ok(())).is_empty());

    announced(&mut harness, VideoLimits::default());
    let third = change(&mut harness, WEBCAM_BITRATE, "800 kbit/s");
    let expected = VideoLimits {
        webcam_bitrate: WebcamBitrate::new(800).unwrap(),
        ..VideoLimits::default()
    };
    assert_eq!(third, expected);
}

/// F475: a refusal is said in the menu, the values do not move, and the
/// refused change does not go with the one made meanwhile.
#[test]
fn a_refused_limit_is_said() {
    let mut harness = menu(Role::Admin, AdminTab::Server);
    let before = values(&harness);
    change(&mut harness, SHARE_DEFINITION, "720p");
    assert!(pick(&mut harness, WEBCAMS, "4").is_empty());
    let refusal = RequestError::Rejected(ErrorCode::Forbidden);
    let next = asked(&answered(&mut harness, Err(refusal)));
    assert_eq!(next.share_definition, ShareDefinition::MAX);
    assert_eq!(next.webcams_per_channel.get(), 4);
    let text = error(&harness).expect("refusal shown");
    assert!(text.starts_with("Limites des vidéos : "), "{text}");
    assert!(text.contains("Action réservée aux admins"), "{text}");
    assert_eq!(values(&harness), before);
    pick(&mut harness, WEBCAMS, "2");
    assert_eq!(error(&harness), None);
}

/// F475: the refusal of a server is not said in the menu of another one.
#[test]
fn a_refusal_stays_out_of_the_menu_of_another_server() {
    let mut harness = menu(Role::Admin, AdminTab::Server);
    harness.connect(2, "Beta", Role::Admin);
    change(&mut harness, SHARE_DEFINITION, "720p");
    harness.intent(Intent::Cancel);
    harness.intent(Intent::SelectServer(ServerId(2)));
    harness.intent(Intent::Admin(AdminIntent::Open));
    answered(&mut harness, Err(RequestError::Interrupted));
    assert_eq!(admin_view(&harness).expect("menu").title, "Beta");
    assert_eq!(error(&harness), None);
    let notice = harness.view().notice.expect("banner");
    assert!(notice.starts_with("Limites des vidéos : "), "{notice}");
}

fn webcam_right(harness: &Harness, id: u64) -> Option<SelectView> {
    let channels = admin_view(harness).expect("administration menu").channels;
    let mut channels = channels.into_iter();
    let found = channels.find(|item| item.id == channel(id));
    found.expect("channel").webcam
}

/// The file or another admin changes the right of the voice channel.
fn right_changed(harness: &mut Harness, right: SharePolicy) {
    let state = harness.states.servers.get(&A).expect("server");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for channel in &mut channels {
        if let ChannelKind::Voice { webcam, .. } = &mut channel.kind {
            *webcam = right;
        }
    }
    let layout = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    harness.message(A, layout);
}

/// F469: the right of each voice channel, apart from the one to share; the
/// change comes back from the server, whoever made it, and a refusal is
/// said. A text channel has none.
#[test]
fn an_admin_sets_the_webcam_right_of_a_voice_channel() {
    let mut harness = menu(Role::Admin, AdminTab::Channels);
    let right = webcam_right(&harness, SALON).expect("voice channel");
    let labels: Vec<&str> = right.options.iter().map(|o| o.label.as_str()).collect();
    assert_eq!(labels, ["Tout le monde", "Admins seulement", "Personne"]);
    assert_eq!(right.value, "Tout le monde");
    let channels = admin_view(&harness).unwrap().channels;
    let with_right = channels.iter().filter(|item| item.webcam.is_some());
    assert_eq!(with_right.count(), 1);

    let commands = choose(&mut harness, &right, "Personne");
    assert!(
        matches!(
            commands.as_slice(),
            [Command::Request {
                server: A,
                message: ClientMessage::Video(VideoRequest::SetChannelWebcam {
                    channel_id,
                    policy: SharePolicy::Nobody,
                }),
                purpose: Purpose::Admin(AdminAction::WebcamPolicy),
            }] if *channel_id == channel(SALON)
        ),
        "{commands:?}"
    );
    assert_eq!(
        webcam_right(&harness, SALON).unwrap().value,
        "Tout le monde"
    );

    let refusal = RequestError::Rejected(ErrorCode::Forbidden);
    let purpose = Purpose::Admin(AdminAction::WebcamPolicy);
    harness.model.request_failed(A, purpose, &refusal);
    let text = error(&harness).expect("refusal shown");
    assert!(text.starts_with("Droit d'allumer sa webcam : "), "{text}");

    right_changed(&mut harness, SharePolicy::Admins);
    assert_eq!(
        webcam_right(&harness, SALON).unwrap().value,
        "Admins seulement"
    );
}

/// F469, F475: these settings are for admins only; they go with the role,
/// and a member sends nothing.
#[test]
fn only_an_admin_has_the_video_settings() {
    let actions = [
        AdminIntent::SetVideoLimit(VideoLimit::ShareFrameRate(FrameRate::Fps30)),
        AdminIntent::SetChannelWebcam(channel(SALON), SharePolicy::Nobody),
    ];
    let mut member = menu(Role::Member, AdminTab::Server);
    let mut demoted = menu(Role::Admin, AdminTab::Server);
    assert!(admin_view(&demoted).is_some());
    let demotion = ServerMessage::RoleChanged {
        user_id: user(ME),
        role: Role::Member,
    };
    demoted.message(A, demotion);
    for harness in [&mut member, &mut demoted] {
        assert_eq!(admin_view(harness), None);
        for action in actions.clone() {
            assert!(harness.intent(Intent::Admin(action)).is_empty());
        }
    }
}
