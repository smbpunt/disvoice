//! F518: "Watch together" on the preview of a video, each state of the
//! button and what a click sends.

use disvoice_protocol::{
    ChannelKind, DirectEvent, ErrorCode, FeatureState, LinkPreview, LinkPreviewEvent, MessageBody,
    MessageContent, PlaybackPolicy, PlaybackTarget, VoiceLeaveReason,
};

use super::super::alerts::{notice, voice_left};
use super::super::{DISCUSSION, message, message_id};
use super::commands::{LINK, chatting, features, offered, typed};
use super::*;
use crate::app::command::Asked;
use crate::app::intent::LinkPreviewIntent;
use crate::app::view::{LinkPreviewView, WatchTogetherView};
use crate::servers::{ConnectionStatus, RequestError};
use crate::state::conversations::fixtures::{direct, group_of, participant};
use crate::state::preview_fixtures::{image, page, video};

/// Message of bob whose preview is tried.
const LINKED: u64 = 50;
const HOST: &str = "youtu.be";

/// "discussion" on screen, where bob wrote `body` with this preview.
fn shared(role: Role, body: &str, preview: LinkPreview) -> Rig {
    let mut rig = chatting(role);
    written(&mut rig, DISCUSSION, (body, preview));
    rig
}

/// bob writes `body` in this channel or conversation, with this preview.
fn written(rig: &mut Rig, place: u64, (body, preview): (&str, LinkPreview)) {
    let mut sent = message(LINKED, place, BOB);
    sent.content = MessageContent::text(MessageBody::new(body).unwrap());
    rig.harness
        .message(A, ServerMessage::MessageCreated { message: sent });
    let added = LinkPreviewEvent::LinkPreviewAdded {
        channel_id: channel(place),
        message_id: message_id(LINKED),
        preview,
    };
    rig.harness.message(A, ServerMessage::LinkPreview(added));
}

fn with_video(role: Role) -> Rig {
    shared(role, LINK, video(LINK, HOST, "Un titre"))
}

/// The button, under the message of bob.
fn button(rig: &Rig) -> Option<WatchTogetherView> {
    let view = rig.harness.server_view();
    let messages = &view.chat().expect("displayed chat").messages;
    let shown = messages.iter().find(|shown| shown.id == message_id(LINKED));
    match shown.expect("message").link_preview.clone()? {
        LinkPreviewView::Card(card) => card.watch,
        LinkPreviewView::Image(_) => None,
    }
}

/// Why it is greyed; its click, if one still came, sends nothing.
fn greyed(rig: &mut Rig) -> String {
    let why = button(rig).expect("button").action.unwrap_err();
    assert!(clicked(rig).is_empty(), "{why}");
    why
}

fn click() -> Intent {
    Intent::LinkPreview(LinkPreviewIntent::WatchTogether(message_id(LINKED)))
}

fn clicked(rig: &mut Rig) -> Vec<Command> {
    let mut commands = rig.harness.intent(click());
    commands.retain(|command| matches!(command, Command::Ask { .. } | Command::Request { .. }));
    commands
}

fn right(rig: &mut Rig, policy: PlaybackPolicy) {
    let state = rig.harness.states.servers.get(&A).expect("server");
    let categories = state.categories().to_vec();
    let mut channels = state.channels().to_vec();
    for channel in &mut channels {
        if let ChannelKind::Voice { playback, .. } = &mut channel.kind {
            *playback = policy;
        }
    }
    let layout = ServerMessage::LayoutChanged {
        categories,
        channels,
    };
    rig.harness.message(A, layout);
}

/// The server reads the video in the message; its note goes to the channel of
/// the link. The answer is said as that of a command.
#[test]
fn a_click_launches_the_video_of_the_message() {
    let mut rig = with_video(Role::Member);
    let shown = button(&rig).expect("button");
    assert_eq!(shown.label, "Regarder ensemble");
    assert_eq!(shown.action, Ok(click()));
    let commands = clicked(&mut rig);
    let [
        Command::Ask {
            server: A,
            message: ClientMessage::Playback(request),
            asked: Asked::Launch(ticket),
        },
    ] = commands.as_slice()
    else {
        panic!("a launch expected, got {commands:?}");
    };
    let expected = PlaybackRequest::StartPlayback {
        text_channel_id: channel(DISCUSSION),
        media: PlaybackMedia::Video,
        target: PlaybackTarget::Message {
            message_id: message_id(LINKED),
        },
    };
    assert_eq!(*request, expected);
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    let answer = (Asked::Launch(*ticket), refused);
    let states = &rig.harness.states;
    rig.harness.model.reply_arrived(A, answer, states);
    let said = notice(&rig.harness).expect("refusal said");
    assert!(said.starts_with("Le droit de ce canal vocal"), "{said}");
}

#[test]
fn a_double_click_launches_once() {
    let mut rig = with_video(Role::Member);
    assert_eq!(clicked(&mut rig).len(), 1);
    assert!(clicked(&mut rig).is_empty());
    advance(&mut rig.harness, Duration::from_secs(1));
    assert_eq!(clicked(&mut rig).len(), 1, "wanted again");
}

#[test]
fn out_of_voice_it_is_greyed_with_the_reason() {
    let elsewhere = "Rejoignez d'abord un canal vocal de ce serveur";
    let mut rig = with_video(Role::Admin);
    rig.harness.intent(Intent::LeaveVoice);
    rig.harness
        .message(A, voice_left(ME, SALON, VoiceLeaveReason::Left));
    assert_eq!(greyed(&mut rig), elsewhere);
    // In voice on another server.
    let mut rig = with_video(Role::Admin);
    rig.harness.connect(2, "Deux", Role::Member);
    rig.harness.states.voice = Some((crate::servers::ServerId(2), channel(SALON)));
    assert_eq!(greyed(&mut rig), elsewhere);
}

/// The connection lost, the last known state stays on screen.
#[test]
fn offline_it_is_greyed_with_the_reason() {
    let mut rig = with_video(Role::Member);
    let lost = ConnectionStatus::Reconnecting {
        attempt: 1,
        retry_in: Duration::from_secs(1),
        cause: crate::servers::RetryCause::Lost,
    };
    rig.harness.event(A, ServerEventKind::Status(lost));
    assert_eq!(greyed(&mut rig), "Pas connecté au serveur");
}

/// F541: "nobody" holds for the admins too.
#[test]
fn without_the_right_it_is_greyed_with_the_reason() {
    let refused = [
        (Role::Member, PlaybackPolicy::Admins),
        (Role::Member, PlaybackPolicy::Nobody),
        (Role::Admin, PlaybackPolicy::Nobody),
    ];
    for (role, policy) in refused {
        let mut rig = with_video(role);
        right(&mut rig, policy);
        let why = greyed(&mut rig);
        assert!(why.starts_with("Le droit de ce canal vocal"), "{why}");
    }
    let mut rig = with_video(Role::Admin);
    right(&mut rig, PlaybackPolicy::Admins);
    assert_eq!(clicked(&mut rig).len(), 1);
}

/// F542: absent, not greyed.
#[test]
fn switched_off_it_is_absent() {
    let mut rig = with_video(Role::Admin);
    features(&mut rig, FeatureState::Disabled, FeatureState::Disabled);
    assert_eq!(button(&rig), None);
    assert!(clicked(&mut rig).is_empty());
    typed(&mut rig, "!");
    assert!(offered(&rig).is_empty(), "no command either");
    features(&mut rig, FeatureState::Enabled, FeatureState::Disabled);
    assert!(button(&rig).is_some());
    typed(&mut rig, "!w");
    assert!(!offered(&rig).is_empty());
}

/// Neither a playlist, nor a channel, nor another site, nor an image.
#[test]
fn only_a_video_has_it() {
    let playlist = "https://www.youtube.com/playlist?list=PLrAXtmErZgOeiKm4sgNOknGvNjby9efdf";
    let channel = "https://www.youtube.com/@chaine";
    let previews = [
        (playlist, page(playlist, "www.youtube.com", "Une liste")),
        (channel, page(channel, "www.youtube.com", "Une chaîne")),
        (
            "https://exemple.fr/a",
            page("https://exemple.fr/a", "exemple.fr", "Une page"),
        ),
        (
            "https://exemple.fr/a.png",
            image("https://exemple.fr/a.png", "exemple.fr"),
        ),
    ];
    for (url, preview) in previews {
        let mut rig = shared(Role::Admin, url, preview);
        assert_eq!(button(&rig), None, "{url}");
        assert!(clicked(&mut rig).is_empty(), "{url}");
    }
}

/// A preview that does not show launches nothing.
#[test]
fn a_hidden_preview_launches_nothing() {
    let spoiler = format!("||{LINK}||");
    let mut rig = shared(Role::Member, &spoiler, video(LINK, HOST, "Un titre"));
    assert_eq!(button(&rig), None);
    assert!(clicked(&mut rig).is_empty());
    let mut rig = with_video(Role::Member);
    rig.harness
        .intent(Intent::LinkPreview(LinkPreviewIntent::ToggleHidden));
    assert!(clicked(&mut rig).is_empty());
}

/// F518: neither a direct message nor a group has it, even for an admin in
/// voice, though the preview shows.
#[test]
fn a_conversation_does_not_have_it() {
    const PLACE: u64 = 40;
    let me = || participant(ME, "alice");
    let conversations = [
        direct(PLACE, (me(), participant(BOB, "bob")), 5_000, (None, 0)),
        group_of(PLACE, vec![me(), participant(BOB, "bob")], (user(ME), None)),
    ];
    for conversation in conversations {
        let mut rig = chatting(Role::Admin);
        let opened = DirectEvent::ConversationOpened { conversation };
        rig.harness.message(A, ServerMessage::Direct(opened));
        rig.intent(Intent::SelectChannel(channel(PLACE)));
        let sent = (LINK, video(LINK, HOST, "Un titre"));
        written(&mut rig, PLACE, sent);
        let view = rig.harness.server_view();
        let chat = view.chat().expect("displayed chat");
        assert_eq!(chat.id, channel(PLACE));
        assert!(chat.messages[0].link_preview.is_some(), "the card shows");
        assert_eq!(button(&rig), None);
        assert!(clicked(&mut rig).is_empty());
    }
}
