//! Webcam turned on in my channel (F483), and turned off by an admin (F477),
//! without a network. What the target is told is in `webcam_ends`.

use disvoice_protocol::{
    ClientMessage, ErrorCode, Role, ServerMessage, ShareStopReason, VideoEvent, VideoRequest,
};

use super::alerts::{A, JEUX, cues, in_salon, notice, with_voice_channel};
use super::share::{in_voice, share_request};
use super::share_watch::CAROLE;
use super::webcam::filming;
use super::webcams::on;
use super::{BOB, Harness, ME, SALON, channel, user};
use crate::app::command::{Purpose, ShareRequest, WebcamCommand};
use crate::app::intent::{CueIntent, Intent, WebcamIntent};
use crate::app::view::{ChannelItem, WebcamItemView};
use crate::audio::{CueCategory, CueKind};
use crate::servers::RequestError;

fn on_in(id: u64, room: u64) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStarted {
        user_id: user(id),
        channel_id: channel(room),
    })
}

fn off_for(id: u64, reason: ShareStopReason) -> ServerMessage {
    ServerMessage::Video(VideoEvent::WebcamStopped {
        user_id: user(id),
        channel_id: channel(SALON),
        reason,
    })
}

fn salon(harness: &Harness) -> ChannelItem {
    let groups = harness.server_view().groups.into_iter();
    let mut channels = groups.flat_map(|group| group.channels);
    channels
        .find(|item| item.id == channel(SALON))
        .expect("the room")
}

/// F483: turned on in my channel by someone else, it is heard once, by its own
/// sound, without a banner; never mine, nor that of another channel, nor one
/// that was already on when I came.
#[test]
fn a_webcam_turned_on_is_heard_once_and_never_mine() {
    let mut harness = in_salon(Role::Member);
    with_voice_channel(&mut harness, disvoice_protocol::ChannelAudience::Everyone);
    assert_eq!(cues(&harness.message(A, on(BOB))), [CueKind::WebcamStarted]);
    assert_eq!(notice(&harness), None);
    assert_ne!(CueKind::WebcamStarted, CueKind::ShareStarted);
    assert!(cues(&harness.message(A, on(ME))).is_empty(), "mine");
    let elsewhere = on_in(CAROLE, JEUX);
    assert!(cues(&harness.message(A, elsewhere)).is_empty());

    let mut late = Harness::new();
    late.connect(1, "Alpha", Role::Member);
    assert!(cues(&late.message(A, on(BOB))).is_empty(), "not in voice");
    let entering = late.intent(Intent::JoinVoice(channel(SALON)));
    assert!(!cues(&entering).contains(&CueKind::WebcamStarted));
}

/// F483: turned off, by anyone, it makes no sound.
#[test]
fn a_webcam_turned_off_is_not_heard() {
    for reason in [
        ShareStopReason::Stopped,
        ShareStopReason::StoppedByAdmin,
        ShareStopReason::LeftVoice,
        ShareStopReason::NotAllowed,
    ] {
        for who in [BOB, ME] {
            let mut harness = in_salon(Role::Member);
            harness.message(A, on(who));
            let commands = harness.message(A, off_for(who, reason));
            assert!(cues(&commands).is_empty(), "{who} {reason:?}");
        }
    }
}

/// F483: its switch and its "Listen" button are in "Share and webcam", with
/// the sounds of the shares.
#[test]
fn the_webcam_sound_has_its_switch_and_its_button() {
    let mut harness = in_salon(Role::Member);
    let listened = harness.intent(Intent::Cues(CueIntent::Listen(CueKind::WebcamStarted)));
    assert_eq!(listened.len(), 1);
    assert_eq!(CueKind::WebcamStarted.category(), CueCategory::ScreenShare);
    harness.intent(Intent::Cues(CueIntent::ToggleCue(CueKind::WebcamStarted)));
    assert!(
        cues(&harness.message(A, on(BOB))).is_empty(),
        "switched off"
    );
    harness.intent(Intent::Cues(CueIntent::ToggleCue(CueKind::WebcamStarted)));
    let category = CueCategory::ScreenShare;
    harness.intent(Intent::Cues(CueIntent::ToggleCategory(category)));
    harness.message(A, off_for(BOB, ShareStopReason::Stopped));
    assert!(
        cues(&harness.message(A, on(BOB))).is_empty(),
        "its category"
    );
}

/// F477: an admin turns off the webcam of another where they stop a share, in
/// the channel list, never seen by the others; a refusal is said.
#[test]
fn an_admin_turns_off_the_webcam_of_another() {
    let mut member = in_voice(Role::Member);
    member.message(A, on(BOB));
    assert!(salon(&member).webcams.is_empty());
    let turn_off = Intent::Webcam(WebcamIntent::StopOther(user(BOB)));
    assert!(member.intent(turn_off.clone()).is_empty(), "not an admin");

    let mut harness = in_voice(Role::Admin);
    assert!(harness.intent(turn_off.clone()).is_empty(), "not on");
    harness.message(A, on(BOB));
    harness.message(A, on(ME));
    let row = WebcamItemView {
        user: user(BOB),
        label: "Webcam de bob allumée".into(),
        turn_off: turn_off.clone(),
    };
    assert_eq!(salon(&harness).webcams, [row], "not mine");
    let commands = harness.intent(turn_off);
    let stop = VideoRequest::StopWebcam { user_id: user(BOB) };
    let request = (ClientMessage::Video(stop), ShareRequest::StopWebcam);
    assert_eq!(share_request(&commands), Some(request));
    let refused = Err(RequestError::Rejected(ErrorCode::Forbidden));
    let purpose = Purpose::Share(ShareRequest::StopWebcam);
    let model = &mut harness.model;
    model.request_answered(A, purpose, refused, &harness.states);
    let said = notice(&harness).expect("refusal said");
    assert!(said.starts_with("Arrêt de la webcam impossible"), "{said}");
    harness.message(A, off_for(BOB, ShareStopReason::StoppedByAdmin));
    assert!(salon(&harness).webcams.is_empty());
}

/// F477: turning off that of another leaves mine on; turned off by an admin,
/// mine can be turned on again.
#[test]
fn mine_is_apart_and_can_be_turned_on_again() {
    let mut harness = in_voice(Role::Admin);
    filming(&mut harness);
    harness.message(A, on(BOB));
    harness.intent(Intent::Webcam(WebcamIntent::StopOther(user(BOB))));
    assert!(harness.model.webcam.is_live());
    let commands = harness.message(A, off_for(ME, ShareStopReason::StoppedByAdmin));
    assert_eq!(super::webcam::effects(&commands), [WebcamCommand::Stop]);
    assert_eq!(
        notice(&harness).as_deref(),
        Some("Un admin a éteint votre webcam")
    );
    assert!(!harness.model.webcam.is_live(), "never by itself");
    filming(&mut harness);
    assert!(harness.model.webcam.is_live());
}
