//! A right lost has its effect at once, whatever takes it away (F607), against
//! a real server: each right of a channel by each cause. What goes on ends, the
//! same thing asked again is refused, and nobody hears of it; the other rights
//! stay.

mod access_common;
mod common;
mod files_common;
mod last_seen_common;
mod lost_common;
mod play_common;
mod profile_common;
mod raw_common;
mod role_common;
mod storage_common;
mod youtube_common;

use disvoice_protocol::{ChannelAction, ErrorCode, MentionSet};
use lost_common::{Begun, Cause, Scene, said_of, share, speaking, webcam};
use play_common::{Launched, Refused};

/// What bob is told of alice when she loses this.
fn ended(action: ChannelAction) -> &'static [&'static str] {
    match action {
        ChannelAction::View => &["share_stopped", "webcam_stopped", "voice_left"],
        ChannelAction::Speak => &["speaking_changed", "speech_right_changed"],
        ChannelAction::Share => &["share_stopped"],
        ChannelAction::Webcam => &["webcam_stopped"],
        ChannelAction::Write
        | ChannelAction::React
        | ChannelAction::SendFiles
        | ChannelAction::MentionEveryone
        | ChannelAction::Launch
        | ChannelAction::Control => &[],
    }
}

/// Each right of the channel lost by this cause.
async fn check(cause: Cause) {
    for action in ChannelAction::ALL {
        println!("{action:?} lost: {cause:?}");
        let mut scene = Scene::open(cause, action).await;
        let begun = scene.begin().await;
        scene.lose().await;
        let told = scene.bench.told(&mut scene.bob).await;
        let mut said = said_of(scene.alice.user_id, &told);
        said.sort_unstable();
        let mut expected = ended(action).to_vec();
        expected.sort_unstable();
        assert_eq!(said, expected);
        queue_keeps(&mut scene, action).await;
        does_the_rest(&mut scene, begun).await;
        scene.bench.server.shutdown().await;
    }
}

/// What alice launched left the queue, what plays included, or stays.
async fn queue_keeps(scene: &mut Scene, action: ChannelAction) {
    let shown = scene.bench.state(scene.place).await;
    let expected = match action {
        ChannelAction::Launch | ChannelAction::View => vec!["de bob"],
        _ => vec!["un", "deux", "de bob"],
    };
    assert_eq!(shown.titles(), expected);
}

/// Alice asks for everything again.
async fn does_the_rest(scene: &mut Scene, begun: Begun) {
    let writes = scene.expected(ChannelAction::Write, ErrorCode::Forbidden);
    let uploads = scene.expected(ChannelAction::SendFiles, scene_files_refusal(scene));
    let (place, files) = (scene.place, scene.keeps(ChannelAction::SendFiles));
    if files {
        assert!(begun.upload.finish().await, "the file goes on");
    } else {
        begun.upload.cut().await;
    }
    let sent = scene.alice.send(place, Some("@tous après"), &[]).await;
    let everyone = scene.keeps(ChannelAction::MentionEveryone);
    let mentions = sent
        .as_ref()
        .map(|message| message.mentions == MentionSet::Everyone);
    assert_eq!(mentions, writes.as_ref().map(|()| everyone));
    let edited = scene.alice.edit(begun.own, Some("après"), &[]).await;
    assert_eq!(edited.is_ok(), writes.is_ok(), "{edited:?}");
    let again = files_common::file("b", 1);
    let begins = scene.alice.begin(place, again).await.map(|_| ());
    assert_eq!(begins, uploads);
    let reacts = scene.react(begun.other).await;
    assert_eq!(reacts.is_ok(), scene.keeps(ChannelAction::React));
    does_in_voice(scene).await;
    let controlled = scene.control(begun.entry).await;
    let refused = controlled == Err(ErrorCode::Forbidden);
    assert_eq!(refused, !scene.keeps(ChannelAction::Control));
    nobody_hears(scene).await;
}

/// Files are written: without writing, this is what is refused.
fn scene_files_refusal(scene: &Scene) -> ErrorCode {
    if scene.keeps(ChannelAction::Write) {
        ErrorCode::FilesNotAllowed
    } else {
        ErrorCode::Forbidden
    }
}

async fn does_in_voice(scene: &mut Scene) {
    for (action, request) in [
        (ChannelAction::Speak, speaking()),
        (ChannelAction::Share, share()),
        (ChannelAction::Webcam, webcam()),
    ] {
        // Still there, a video is the one that already goes on.
        let answer = scene.alice.ask(request).await.0;
        let refused = match answer {
            Ok(()) => false,
            // Out of voice.
            Err(ErrorCode::InvalidState) => !scene.keeps(ChannelAction::View),
            Err(error) => error == ErrorCode::Forbidden,
        };
        assert_eq!(refused, !scene.keeps(action), "{action:?}");
    }
    let launched: Launched = scene.bench.launch(&mut scene.alice, "trois").await;
    match launched {
        Ok(_) => assert!(scene.keeps(ChannelAction::Launch)),
        Err(Refused::Error(ErrorCode::Forbidden | ErrorCode::InvalidState)) => {
            assert!(!scene.keeps(ChannelAction::Launch));
        }
        Err(other) => panic!("{other:?}"),
    }
}

/// Of all that, bob is told what was accepted, and nothing else.
async fn nobody_hears(scene: &mut Scene) {
    let told = scene.bench.told(&mut scene.bob).await;
    let said = said_of(scene.alice.user_id, &told);
    for (action, kind) in [
        (ChannelAction::Write, "message_created"),
        (ChannelAction::Write, "message_edited"),
        (ChannelAction::React, "reaction_changed"),
    ] {
        let heard = said.iter().any(|said| said == kind);
        assert_eq!(heard, scene.keeps(action), "{kind}");
    }
    for kind in [
        "share_started",
        "webcam_started",
        "speaking_changed",
        "voice_joined",
    ] {
        assert!(!said.iter().any(|said| said == kind), "{kind}");
    }
}

#[tokio::test]
async fn a_role_taken_back() {
    check(Cause::RoleRevoked).await;
}

#[tokio::test]
async fn the_parent_of_a_role_changed() {
    check(Cause::ParentChanged).await;
}

#[tokio::test]
async fn a_role_deleted() {
    check(Cause::RoleDeleted).await;
}

#[tokio::test]
async fn the_list_of_the_channel_changed() {
    check(Cause::ChannelList).await;
}

#[tokio::test]
async fn the_list_of_the_category_changed() {
    check(Cause::CategoryList).await;
}

#[tokio::test]
async fn the_list_of_the_server_changed() {
    check(Cause::ServerList).await;
}

#[tokio::test]
async fn the_channel_moved() {
    check(Cause::ChannelMoved).await;
}

#[tokio::test]
async fn the_category_deleted() {
    check(Cause::CategoryDeleted).await;
}

#[tokio::test]
async fn the_configuration_applied() {
    check(Cause::ConfigFile).await;
}
