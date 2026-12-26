//! Music and videos in the admin menu (F541, F542): the right of each voice
//! channel and the switch of the server, as the server last told them.

use disvoice_protocol::{
    ChannelKind, ClientMessage, DirectEvent, ErrorCode, FeatureState, PlaybackPolicy,
    PlaybackRequest, Role, ServerFeatures, ServerMessage,
};

use super::{Harness, ME, SALON, channel, user};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{AdminIntent, AdminTab, Intent};
use crate::app::view::{AdminView, ModalView, SelectView};
use crate::i18n::AdminAction;
use crate::servers::{RequestError, ServerId};

const A: ServerId = ServerId(1);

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

fn right(harness: &Harness) -> SelectView {
    let channels = admin_view(harness).expect("administration menu").channels;
    let mut voice = channels.into_iter().filter_map(|item| {
        assert_eq!(item.playback.is_some(), item.id == channel(SALON));
        item.playback
    });
    voice.next().expect("voice channel")
}

fn switch(harness: &Harness) -> SelectView {
    admin_view(harness).expect("administration menu").playback
}

fn labels(view: &SelectView) -> Vec<&str> {
    let options = view.options.iter();
    options.map(|option| option.label.as_str()).collect()
}

/// The only request, to `A`, with the action it is named after.
fn asked(commands: &[Command]) -> (PlaybackRequest, AdminAction) {
    match commands {
        [
            Command::Request {
                server: A,
                message: ClientMessage::Playback(request),
                purpose: Purpose::Admin(action),
            },
        ] => (request.clone(), *action),
        other => panic!("one request expected, got {other:?}"),
    }
}

/// The server refuses `action`; what the menu says.
fn refused(harness: &mut Harness, action: AdminAction) -> String {
    let refusal = RequestError::Rejected(ErrorCode::Forbidden);
    let purpose = Purpose::Admin(action);
    harness.model.request_failed(A, purpose, &refusal);
    let view = admin_view(harness).expect("administration menu");
    view.error.expect("refusal shown")
}

#[test]
fn an_admin_sets_who_may_launch_in_a_voice_channel() {
    let mut harness = menu(Role::Admin, AdminTab::Channels);
    let shown = right(&harness);
    assert_eq!(shown.value, "Tout le monde");
    assert_eq!(
        labels(&shown),
        ["Tout le monde", "Admins seulement", "Personne"]
    );
    let commands = harness.choose(&shown, "Personne");
    let (request, action) = asked(&commands);
    let expected = PlaybackRequest::SetChannelPlayback {
        channel_id: channel(SALON),
        policy: PlaybackPolicy::Nobody,
    };
    assert_eq!(request, expected);
    assert_eq!(right(&harness).value, "Tout le monde", "not told yet");
    let text = refused(&mut harness, action);
    assert!(
        text.starts_with("Droit de lancer musique et vidéos : "),
        "{text}"
    );
    // Changed elsewhere: another admin, or the file.
    let state = harness.states.servers.get(&A).expect("server");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for channel in &mut channels {
        if let ChannelKind::Voice { playback, .. } = &mut channel.kind {
            *playback = PlaybackPolicy::Admins;
        }
    }
    let layout = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    harness.message(A, layout);
    assert_eq!(right(&harness).value, "Admins seulement");
}

#[test]
fn an_admin_switches_the_function_off_for_the_server() {
    let mut harness = menu(Role::Admin, AdminTab::Server);
    let shown = switch(&harness);
    assert_eq!(shown.value, "Activées");
    assert_eq!(labels(&shown), ["Activées", "Coupées"]);
    let commands = harness.choose(&shown, "Coupées");
    let (request, action) = asked(&commands);
    let state = FeatureState::Disabled;
    assert_eq!(request, PlaybackRequest::SetPlaybackEnabled { state });
    assert_eq!(switch(&harness).value, "Activées", "not told yet");
    let text = refused(&mut harness, action);
    assert!(
        text.starts_with("Musique et vidéos du serveur : "),
        "{text}"
    );
    let features = ServerFeatures {
        playback: state,
        ..ServerFeatures::default()
    };
    let changed = DirectEvent::ServerFeaturesChanged { features };
    harness.message(A, ServerMessage::Direct(changed));
    assert_eq!(switch(&harness).value, "Coupées");
}

#[test]
fn only_an_admin_has_these_settings() {
    let actions = [
        AdminIntent::SetChannelPlayback(channel(SALON), PlaybackPolicy::Nobody),
        AdminIntent::SetPlaybackEnabled(FeatureState::Disabled),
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
