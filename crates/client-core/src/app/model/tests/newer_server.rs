//! T289, F622: what a newer server says and this version does not know is told
//! in the words of everybody, without a network: a message, what was done to
//! me, why my share or my webcam stopped.

use crate::state::Role;
use disvoice_protocol::{
    ChatMessage, MessageContent, ProfileEvent, ProfileModeration, QuotedContent, Reply,
    ServerMessage, ShareAudio, ShareStopReason, VoiceLeaveReason,
};

use super::alerts::{cues, in_salon, voice_left};
use super::message_menu::offered;
use super::replies::{created, reply};
use super::share::{A, go_live, in_voice};
use super::webcam::{filming, stopped};
use super::{ANNONCES, BOB, Harness, ME, SALON, channel, message, user};
use crate::app::intent::Intent;
use crate::app::view::MessageAction::{CopyText, Edit};
use crate::app::view::{MessageView, QuoteView};
use crate::audio::CueKind;
use crate::i18n::LanguageChoice;

const UNREADABLE: &str = "Message non pris en charge : mettez l'application à jour pour le lire";

fn last(harness: &Harness) -> MessageView {
    let server = harness.server_view();
    let chat = server.chat().expect("displayed chat");
    chat.messages.last().cloned().expect("a message")
}

fn plain(shown: &MessageView) -> String {
    shown.text.runs().map(|run| run.text.as_str()).collect()
}

/// The message says it cannot be read, in the language of the application;
/// there is nothing to copy nor to edit, even in mine.
#[test]
fn a_message_of_an_unknown_kind_says_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let unknown = ChatMessage {
        content: MessageContent::Unknown,
        ..message(201, ANNONCES, ME)
    };
    created(&mut harness, unknown);
    let shown = last(&harness);
    assert_eq!(plain(&shown), UNREADABLE);
    assert_eq!(shown.body, "");
    let actions = offered(&mut harness, 201);
    assert!(!actions.contains(&CopyText) && !actions.contains(&Edit));
    harness.intent(Intent::SetLanguage(LanguageChoice::En));
    assert_eq!(
        plain(&last(&harness)),
        "Unsupported message: update the app to read it"
    );
}

/// Quoted, it says the same.
#[test]
fn a_quote_of_an_unknown_kind_says_it() {
    let mut harness = Harness::new();
    harness.connect(1, "Un", Role::Member);
    let mut answer = reply(202, BOB, 201, ME, "cité");
    let Some(Reply::Available { content, .. }) = &mut answer.reply else {
        panic!("a quote");
    };
    *content = QuotedContent::Unknown;
    created(&mut harness, answer);
    let Some(QuoteView::Available { excerpt, .. }) = last(&harness).quote else {
        panic!("a quote");
    };
    let text: String = excerpt.iter().map(|part| part.text.as_str()).collect();
    assert_eq!(text, UNREADABLE);
}

/// Taken out of voice, or my profile changed, for a reason of a later version:
/// heard and said, like the others.
#[test]
fn what_was_done_to_me_is_said() {
    let mut harness = in_salon(Role::Member);
    harness.states.voice = None;
    let commands = harness.message(A, voice_left(ME, SALON, VoiceLeaveReason::Unknown));
    assert_eq!(cues(&commands), [CueKind::Removed]);
    assert_eq!(
        harness.view().said(),
        Some("Le serveur « Un » vous a sorti du canal vocal")
    );

    let mut harness = in_salon(Role::Member);
    let action = ProfileModeration::Unknown;
    let moderated = ServerMessage::Profile(ProfileEvent::ProfileModerated { action });
    let commands = harness.message(A, moderated);
    assert_eq!(cues(&commands), [CueKind::ProfileModerated]);
    assert_eq!(
        harness.view().said(),
        Some("Un modérateur a changé votre profil.")
    );
}

/// My share and my webcam stopped by the server say so.
#[test]
fn what_the_server_stops_is_said() {
    let mut harness = in_voice(Role::Member);
    go_live(&mut harness, ShareAudio::Silent);
    let reason = ShareStopReason::Unknown;
    harness.message(
        A,
        ServerMessage::ShareStopped {
            user_id: user(ME),
            channel_id: channel(SALON),
            reason,
        },
    );
    assert_eq!(
        harness.view().said(),
        Some("Le serveur a arrêté votre partage d'écran")
    );

    let mut harness = in_voice(Role::Member);
    filming(&mut harness);
    harness.message(A, stopped(reason));
    assert_eq!(
        harness.view().said(),
        Some("Le serveur a éteint votre webcam")
    );
}
