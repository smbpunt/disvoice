//! A change removes at once what is no longer allowed, what plays included
//! (F525, F541, F542), against a real server: the right of the channel, the
//! role of the person who launched, the switch of the server, the end of the
//! channel, the configuration.

mod common;
mod files_common;
mod play_common;
mod playback_common;
mod raw_common;
mod youtube_common;

use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ClientMessage, ConfigEvent, ConfigRequest, ConfigText, DeletionPolicy, ErrorCode,
    PlaybackEntryId, PlaybackFailure, PlaybackPolicy, PlaybackState, ServerMessage, UserId,
};
use files_common::Session;
use play_common::{Bench, CHANNELS, Launched, Refused, join, watch};
use playback_common::{OFF, ON, set_right, switch};

const REFUSED: Launched = Err(Refused::Error(ErrorCode::Forbidden));

/// Refused once YouTube answered.
const TOO_LATE: Launched = Err(Refused::Failed(PlaybackFailure::NoLongerAllowed));

async fn set_role(admin: &mut Session, user_id: UserId, role: Role) {
    let request = common::roles::set_role(user_id, role);
    admin.ask(request).await.0.unwrap();
}

/// Titles of the queue of this channel, the current one first.
async fn titles(bench: &mut Bench, channel: ChannelId) -> Vec<String> {
    let shown = bench.state(channel).await;
    shown.titles().into_iter().map(str::to_owned).collect()
}

/// Is this entry still in a queue? Watched from outside its channel, it is
/// refused; gone, it makes the request succeed without effect.
async fn exists(bench: &mut Bench, entry: PlaybackEntryId) -> bool {
    watch(&mut bench.root, entry).await == Err(ErrorCode::InvalidState)
}

/// F541: the right goes to the admins, then to nobody, while a video plays:
/// what a member launched stops, then what an admin did; the other channels
/// go on.
#[tokio::test]
async fn closing_the_right_stops_what_plays() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    let mut boss = bench.seated("chef", salon).await;
    set_role(&mut bench.root, boss.user_id, Role::Admin).await;
    let mut bob = bench.seated("bob", jeu).await;
    bench.play(&mut bob, jeu, ("ailleurs", 600)).await;
    bench.play(&mut alice, salon, ("un", 600)).await;
    bench.launch(&mut boss, "du chef").await.unwrap();
    bench.launch(&mut alice, "deux").await.unwrap();

    set_right(&mut bench.root, salon, PlaybackPolicy::Admins)
        .await
        .unwrap();
    assert_eq!(titles(&mut bench, salon).await, ["du chef"]);
    let shown = bench.state(salon).await;
    assert_eq!(shown.at(), (PlaybackState::Waiting, 0));
    assert_eq!(bench.launch(&mut alice, "trois").await, REFUSED);
    assert_eq!(bench.launch(&mut boss, "encore").await, Ok(1));

    set_right(&mut bench.root, salon, PlaybackPolicy::Nobody)
        .await
        .unwrap();
    assert!(titles(&mut bench, salon).await.is_empty());
    assert_eq!(bench.launch(&mut boss, "non").await, REFUSED);
    assert_eq!(titles(&mut bench, jeu).await, ["ailleurs"]);
    let jeu = bench.state(jeu).await;
    assert_eq!(jeu.at().0, PlaybackState::Playing);
    bench.server.shutdown().await;
}

/// F541: launched at the very moment the right is closed, a video is refused
/// or removed: it never stays.
#[tokio::test]
async fn a_launch_does_not_slip_past_a_change_of_right() {
    let mut bench = Bench::start().await;
    let salon = bench.channel("salon");
    let mut alice = bench.seated("alice", salon).await;
    let mut boss = bench.member("chef").await;
    set_role(&mut bench.root, boss.user_id, Role::Admin).await;
    for _ in 0..5 {
        set_right(&mut boss, salon, PlaybackPolicy::Everyone)
            .await
            .unwrap();
        let (closed, launched) = tokio::join!(
            set_right(&mut boss, salon, PlaybackPolicy::Nobody),
            bench.launch(&mut alice, "un"),
        );
        closed.unwrap();
        assert!(
            [Ok(0), REFUSED, TOO_LATE].contains(&launched),
            "{launched:?}"
        );
        assert!(titles(&mut bench, salon).await.is_empty());
    }
    bench.server.shutdown().await;
}

/// F541: a demoted admin loses what they launched where only the admins may,
/// even gone from the server; not elsewhere.
#[tokio::test]
async fn a_demoted_admin_loses_what_they_launched() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    set_right(&mut bench.root, salon, PlaybackPolicy::Admins)
        .await
        .unwrap();
    let _listeners = [
        bench.seated("alice", salon).await,
        bench.seated("bob", jeu).await,
    ];
    let mut boss = bench.seated("chef", jeu).await;
    let mut other = bench.member("adjoint").await;
    for admin in [boss.user_id, other.user_id] {
        set_role(&mut bench.root, admin, Role::Admin).await;
    }
    bench.launch(&mut boss, "ailleurs").await.unwrap();
    join(&mut boss, salon).await.unwrap();
    join(&mut other, salon).await.unwrap();
    bench.play(&mut boss, salon, ("du chef", 600)).await;
    bench.launch(&mut other, "de l'adjoint").await.unwrap();

    set_role(&mut bench.root, boss.user_id, Role::Member).await;
    assert_eq!(titles(&mut bench, salon).await, ["de l'adjoint"]);
    assert_eq!(titles(&mut bench, jeu).await, ["ailleurs"]);
    assert_eq!(bench.launch(&mut boss, "encore").await, REFUSED);

    let gone = other.user_id;
    drop(other);
    let left = |message: &_| {
        matches!(message, ServerMessage::UserDisconnected { user_id, .. }
            if *user_id == gone)
    };
    bench.root.wait_for(left).await;
    assert_eq!(titles(&mut bench, salon).await, ["de l'adjoint"]);
    set_role(&mut bench.root, gone, Role::Member).await;
    assert!(titles(&mut bench, salon).await.is_empty());
    bench.server.shutdown().await;
}

/// F542: switched off while videos play, everything stops everywhere and
/// nothing is launched, by an admin either; switched on again, nothing comes
/// back.
#[tokio::test]
async fn switching_off_stops_everything() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", jeu).await;
    bench.play(&mut alice, salon, ("un", 600)).await;
    bench.launch(&mut alice, "deux").await.unwrap();
    bench.play(&mut bob, jeu, ("ailleurs", 600)).await;
    switch(&mut bench.root, OFF).await.unwrap();
    for channel in [salon, jeu] {
        assert!(titles(&mut bench, channel).await.is_empty());
    }
    let off = Err(Refused::Error(ErrorCode::InvalidState));
    assert_eq!(bench.launch(&mut alice, "trois").await, off);
    switch(&mut bench.root, ON).await.unwrap();
    assert!(titles(&mut bench, salon).await.is_empty());
    assert_eq!(bench.launch(&mut alice, "trois").await, Ok(0));
    bench.server.shutdown().await;
}

/// The configuration applied by the admin, `before` replaced by `after` where
/// it first comes after `section`.
async fn edit_config(bench: &mut Bench, section: &str, (before, after): (&str, &str)) {
    let request = ClientMessage::Config(ConfigRequest::GetConfig);
    let id = 900;
    bench.root.raw.send(id, request).await;
    let read = |message: &_| matches!(message, ServerMessage::Config(ConfigEvent::Config { .. }));
    let ServerMessage::Config(ConfigEvent::Config { toml, revision }) =
        bench.root.wait_for(read).await
    else {
        unreachable!()
    };
    let text = toml.as_str();
    let place = text.find(section).expect("the section");
    let place = place + text[place..].find(before).expect("the line");
    let text = [&text[..place], after, &text[place + before.len()..]].concat();
    let request = ClientMessage::Config(ConfigRequest::ApplyConfig {
        toml: ConfigText::new(text).unwrap(),
        base_revision: revision,
        deletions: DeletionPolicy::Refuse,
    });
    bench.root.ask(request).await.0.unwrap();
}

/// F541, F542: the same through the configuration: a right closed, then the
/// function switched off.
#[tokio::test]
async fn the_configuration_stops_what_it_forbids() {
    let channels = CHANNELS.replacen(
        "name = \"salon\"\ntype = \"voice\"",
        "name = \"salon\"\ntype = \"voice\"\nplayback = \"everyone\"",
        1,
    );
    let mut bench = Bench::with_channels(&format!("{channels}[playback]\nenabled = true\n")).await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", jeu).await;
    bench.play(&mut alice, salon, ("un", 600)).await;
    bench.play(&mut bob, jeu, ("ailleurs", 600)).await;
    let closed = ("playback = \"everyone\"", "playback = \"nobody\"");
    edit_config(&mut bench, "name = \"salon\"", closed).await;
    assert!(titles(&mut bench, salon).await.is_empty());
    assert_eq!(titles(&mut bench, jeu).await, ["ailleurs"]);
    let off = ("enabled = true", "enabled = false");
    edit_config(&mut bench, "\n[playback]\n", off).await;
    assert!(titles(&mut bench, jeu).await.is_empty());
    bench.server.shutdown().await;
}

/// F525: deleted, a channel takes everything with it at once, without the 30
/// seconds of an empty one; the others go on.
#[tokio::test]
async fn a_deleted_channel_stops_what_it_plays() {
    let mut bench = Bench::start().await;
    let (salon, jeu) = (bench.channel("salon"), bench.channel("jeu"));
    let mut alice = bench.seated("alice", salon).await;
    let mut bob = bench.seated("bob", jeu).await;
    let first = bench.play(&mut alice, salon, ("un", 600)).await;
    bench.launch(&mut alice, "deux").await.unwrap();
    let second = bench.state(salon).await.waiting[0].entry_id;
    let elsewhere = bench.play(&mut bob, jeu, ("ailleurs", 600)).await;
    for entry in [first, second, elsewhere] {
        assert!(exists(&mut bench, entry).await);
    }
    let delete = ClientMessage::DeleteChannel { channel_id: salon };
    bench.root.ask(delete).await.0.unwrap();
    assert!(!exists(&mut bench, first).await);
    assert!(!exists(&mut bench, second).await);
    assert!(exists(&mut bench, elsewhere).await);
    // Alice was put out of voice: she launches nothing.
    let nowhere = Err(Refused::Error(ErrorCode::InvalidState));
    assert_eq!(bench.launch(&mut alice, "trois").await, nowhere);
    bench.server.shutdown().await;
}
