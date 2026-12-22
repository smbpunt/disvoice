//! F394, F395: the cross that removes a preview, for its author and for an
//! admin (in a channel, and in a conversation he is in); its click sends
//! `remove_link_preview` at once and opens no warning; the author of a
//! preview an admin removed gets the banner and the sound, nobody else.

use disvoice_protocol::{
    ChannelId, ClientMessage, DirectEvent, ErrorCode, FeatureState, LinkPreviewEvent,
    LinkPreviewRequest, MessageBody, MessageContent, Role, ServerFeatures, ServerMessage,
};

use super::super::alerts::{cues, notice};
use super::super::{ANNONCES, BOB, Harness, ME, channel, message, message_id};
use super::{SERVER, URL, add, harness, post, shown, visible, with_preview};
use crate::app::command::{Command, Purpose};
use crate::app::intent::{Intent, LinkPreviewIntent};
use crate::app::view::{LinkPreviewView, PreviewRemoveView};
use crate::audio::CueKind;
use crate::i18n::LanguageChoice;
use crate::servers::RequestError;
use crate::state::conversations::fixtures::{direct, participant, said};
use crate::state::preview_fixtures::{image, page};

/// Conversation with bob.
const BOB_PLACE: u64 = 40;

/// Connected with this role, message 10 from `author` in "annonces" with a
/// preview.
fn written_by(author: u64, role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    let mut sent = message(10, ANNONCES, author);
    sent.content = MessageContent::text(MessageBody::new(URL).unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
    add(&mut harness, 10, page(URL, "exemple.fr", "Un titre"));
    harness
}

/// Connected with this role, in my conversation with bob, who wrote message
/// 10 with a preview.
fn in_a_conversation(role: Role) -> Harness {
    let mut harness = Harness::new();
    harness.connect(1, "Un", role);
    let conversation = direct(
        BOB_PLACE,
        (participant(ME, "alice"), participant(BOB, "bob")),
        5_000,
        (None, 0),
    );
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ConversationOpened { conversation }),
    );
    harness.intent(Intent::SelectChannel(place()));
    let mut sent = said(10, BOB_PLACE, (BOB, "bob"), 5_000);
    sent.content = MessageContent::text(MessageBody::new(URL).unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
    let event = LinkPreviewEvent::LinkPreviewAdded {
        channel_id: place(),
        message_id: message_id(10),
        preview: page(URL, "exemple.fr", "Un titre"),
    };
    harness.message(SERVER, ServerMessage::LinkPreview(event));
    let displayed = harness.server_view().chat().map(|chat| chat.id);
    assert_eq!(displayed, Some(place()), "the conversation is displayed");
    harness
}

fn place() -> ChannelId {
    channel(BOB_PLACE)
}

/// The cross under message 10, if it has one.
fn cross(harness: &Harness) -> Option<PreviewRemoveView> {
    match shown(harness, 10).link_preview.expect("a preview") {
        LinkPreviewView::Card(card) => card.remove,
        LinkPreviewView::Image(image) => image.remove,
    }
}

fn remove(harness: &mut Harness) -> Vec<Command> {
    harness.intent(Intent::LinkPreview(LinkPreviewIntent::Remove(message_id(
        10,
    ))))
}

fn removal_request(commands: &[Command]) -> Option<(&ClientMessage, &Purpose)> {
    commands.iter().find_map(|command| match command {
        Command::Request {
            message: message @ ClientMessage::LinkPreview(_),
            purpose,
            ..
        } => Some((message, purpose)),
        _ => None,
    })
}

fn moderated(channel_id: ChannelId) -> ServerMessage {
    ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewModerated {
        channel_id,
        message_id: message_id(10),
    })
}

/// F394: the author has the cross, with its tooltip.
#[test]
fn the_author_has_the_cross() {
    let harness = written_by(ME, Role::Member);
    let cross = cross(&harness).expect("cross");
    assert_eq!(cross.label, "Retirer l'aperçu");
    assert_eq!(
        cross.intent,
        Intent::LinkPreview(LinkPreviewIntent::Remove(message_id(10)))
    );
}

/// F395: an admin has it on the preview of another, in a channel.
#[test]
fn an_admin_has_the_cross_in_a_channel() {
    assert!(cross(&written_by(BOB, Role::Admin)).is_some());
}

/// F395, R1: and in a conversation he is in, by his role on the server.
#[test]
fn an_admin_has_the_cross_in_a_conversation() {
    let harness = in_a_conversation(Role::Admin);
    assert!(cross(&harness).is_some());
}

/// F394, F395: another member has none, in a channel or in a conversation.
#[test]
fn another_member_has_no_cross() {
    assert_eq!(cross(&written_by(BOB, Role::Member)), None);
    assert_eq!(cross(&in_a_conversation(Role::Member)), None);
}

/// F386: the image of a direct link has its cross too.
#[test]
fn a_direct_image_has_the_cross() {
    let mut harness = harness();
    let url = "https://exemple.fr/chat.png";
    let mut sent = message(10, ANNONCES, ME);
    sent.content = MessageContent::text(MessageBody::new(url).unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
    add(&mut harness, 10, image(url, "exemple.fr"));
    assert!(matches!(
        shown(&harness, 10).link_preview,
        Some(LinkPreviewView::Image(_))
    ));
    assert!(cross(&harness).is_some());
}

/// F394, A7: the click sends the request at once, without confirmation, and
/// opens no warning; the preview stays until the server removes it.
#[test]
fn the_click_sends_the_request_and_opens_nothing() {
    for harness in [written_by(ME, Role::Member), written_by(BOB, Role::Admin)] {
        let mut harness = harness;
        let click = cross(&harness).expect("cross").intent;
        let commands = harness.intent(click);
        let expected = ClientMessage::LinkPreview(LinkPreviewRequest::RemoveLinkPreview {
            message_id: message_id(10),
        });
        assert_eq!(
            removal_request(&commands),
            Some((&expected, &Purpose::RemovePreview))
        );
        assert_eq!(commands.len(), 1, "{commands:?}");
        assert!(harness.view().modal.is_none(), "no warning, no dialog");
        assert!(visible(&harness), "it goes with `link_preview_removed`");
    }
    let mut admin = in_a_conversation(Role::Admin);
    let commands = remove(&mut admin);
    assert!(removal_request(&commands).is_some());
}

/// The model sends nothing for a preview that is not mine to remove, nor
/// for one that does not show.
#[test]
fn nothing_is_sent_when_the_right_or_the_preview_is_missing() {
    let mut other = written_by(BOB, Role::Member);
    assert!(remove(&mut other).is_empty());
    let mut harness = harness();
    post(&mut harness, 10, URL);
    assert!(remove(&mut harness).is_empty(), "no preview");
    assert!(
        harness
            .intent(Intent::LinkPreview(LinkPreviewIntent::Remove(message_id(
                99
            ))))
            .is_empty()
    );
}

/// A preview that does not show has no view, so no cross, and its removal
/// asks nothing: spoiler, "Hide link previews", feature disabled.
#[test]
fn a_hidden_preview_has_no_cross() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Admin);
    let mut sent = message(10, ANNONCES, ME);
    sent.content = MessageContent::text(MessageBody::new(format!("||{URL}||")).unwrap());
    harness.message(SERVER, ServerMessage::MessageCreated { message: sent });
    add(&mut harness, 10, page(URL, "exemple.fr", "Un titre"));
    assert_eq!(shown(&harness, 10).link_preview, None, "spoiler");
    assert!(remove(&mut harness).is_empty());

    let mut harness = written_by(ME, Role::Admin);
    harness.intent(Intent::LinkPreview(LinkPreviewIntent::ToggleHidden));
    assert_eq!(shown(&harness, 10).link_preview, None, "hide box");
    assert!(remove(&mut harness).is_empty());

    let mut harness = written_by(ME, Role::Admin);
    let features = ServerFeatures {
        link_previews: FeatureState::Disabled,
        ..ServerFeatures::default()
    };
    harness.message(
        SERVER,
        ServerMessage::Direct(DirectEvent::ServerFeaturesChanged { features }),
    );
    assert_eq!(shown(&harness, 10).link_preview, None, "disabled");
    assert!(remove(&mut harness).is_empty());
}

/// F394: the preview goes at `link_preview_removed`, with no banner and no
/// sound: nothing is announced for a removal by the author.
#[test]
fn a_removal_by_the_author_is_silent() {
    let mut harness = with_preview(URL);
    let removed = ServerMessage::LinkPreview(LinkPreviewEvent::LinkPreviewRemoved {
        channel_id: channel(ANNONCES),
        message_id: message_id(10),
    });
    let commands = harness.message(SERVER, removed);
    assert!(!visible(&harness));
    assert!(cues(&commands).is_empty(), "{commands:?}");
    assert_eq!(notice(&harness), None);
}

/// F395, R2: `link_preview_moderated` gives the banner of F134 and the
/// sound "Profile changed by an admin", in French and in English.
#[test]
fn the_author_is_told_when_an_admin_removes_the_preview() {
    let mut harness = written_by(ME, Role::Member);
    let commands = harness.message(SERVER, moderated(channel(ANNONCES)));
    assert_eq!(cues(&commands), [CueKind::ProfileModerated]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin a retiré l'aperçu d'un de vos messages.")
    );
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    assert_eq!(
        notice(&harness).as_deref(),
        Some("An admin removed the preview of one of your messages.")
    );
}

/// A refusal of the server is said in the banner, as for any request.
#[test]
fn a_refusal_is_said_in_the_banner() {
    let mut harness = written_by(ME, Role::Member);
    harness.model.request_failed(
        SERVER,
        Purpose::RemovePreview,
        &RequestError::Rejected(ErrorCode::Forbidden),
    );
    let banner = notice(&harness).expect("banner");
    assert!(
        banner.starts_with("Retrait de l'aperçu impossible : "),
        "{banner}"
    );
    assert!(visible(&harness));
}
