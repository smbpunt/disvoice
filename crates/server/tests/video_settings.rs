//! Limits of the videos and right to send a webcam, set by the requests of
//! an admin on a real server (F469, F470, F472 to F475): who may, who hears
//! it, in which order. The file: see `video_settings_file.rs`; what the
//! relay does of them: `webcam_limits.rs`, `screen_limits.rs`.

mod common;
mod files_common;
mod raw_common;
mod video_settings_common;

use std::net::SocketAddr;

use common::{Client, config_with_admin, start_server};
use disvoice_client_core::Role;
use disvoice_protocol::{
    ChannelId, ClientMessage, ErrorCode, ServerMessage, ShareAudio, SharePolicy, ShareSource,
    ShareStopReason, VideoLimits, VideoRequest, WebcamBitrate, WebcamsPerChannel,
};
use disvoice_server::RunningServer;
use files_common::Session;
use tempfile::TempDir;
use video_settings_common::{
    announced, changed, heard, next_limits, set, set_webcam, sit, start_webcam, webcam_lost,
    webcam_right, welcomed,
};

const CHANNELS: &str = "[[channels]]\nname = \"salon\"\ntype = \"voice\"\n\
                        [[channels]]\nname = \"texte\"\ntype = \"text\"\n";

/// Server with a voice channel, "salon", and a text one, "texte"; its admin.
struct Setup {
    server: RunningServer,
    address: SocketAddr,
    root: Session,
    _data: TempDir,
}

async fn setup() -> Setup {
    let data = tempfile::tempdir().unwrap();
    let admin = Client::new();
    let server = start_server(config_with_admin(&admin, CHANNELS), data.path()).await;
    let address = server.local_addr();
    let root = Session::open(address, &admin, "root").await;
    Setup {
        server,
        address,
        root,
        _data: data,
    }
}

impl Setup {
    async fn member(&self, nickname: &str) -> Session {
        Session::open(self.address, &Client::new(), nickname).await
    }

    async fn role(&mut self, member: &Session, role: Role) {
        let user_id = member.user_id;
        let request = common::roles::set_role(user_id, role);
        self.root.ask(request).await.0.unwrap();
    }
}

/// F470, F472, F473, F475: the defaults on a new server; a change by an
/// admin is heard by everyone and read by a newcomer; the limits already set
/// are acknowledged without being told again.
#[tokio::test]
async fn an_admin_change_reaches_everyone_and_newcomers() {
    let mut setup = setup().await;
    let mut bob = setup.member("bob").await;
    assert_eq!(setup.root.server.video_limits, VideoLimits::default());

    for limits in [changed(6), changed(6), changed(3)] {
        set(&mut setup.root, limits).await.unwrap();
    }
    // Set twice, told once: `changed(3)` comes next.
    assert_eq!(next_limits(&mut bob).await, changed(6));
    assert_eq!(next_limits(&mut bob).await, changed(3));
    assert_eq!(
        welcomed(setup.address, "dave").await.video_limits,
        changed(3)
    );
    // `view_refreshed`, sent to a member just promoted, carries them too.
    setup.role(&bob, Role::Admin).await;
    let refreshed = bob
        .wait_for(|m| matches!(m, ServerMessage::ViewRefreshed { .. }))
        .await;
    let ServerMessage::ViewRefreshed { server: view } = refreshed else {
        unreachable!()
    };
    assert_eq!(view.video_limits, changed(3));
    setup.server.shutdown().await;
}

/// F469, F475: a member sets neither the limits nor the right of a channel;
/// nothing changes and nobody hears anything.
#[tokio::test]
async fn a_member_sets_nothing() {
    let setup = setup().await;
    let mut bob = setup.member("bob").await;
    let mut carol = setup.member("carol").await;
    let lobby = bob.channel("salon");
    assert_eq!(set(&mut bob, changed(6)).await, Err(ErrorCode::Forbidden));
    let refused = set_webcam(&mut bob, lobby, SharePolicy::Nobody).await;
    assert_eq!(refused, Err(ErrorCode::Forbidden));
    let state = welcomed(setup.address, "dave").await;
    assert_eq!(state.video_limits, VideoLimits::default());
    assert_eq!(webcam_right(&state, "salon"), SharePolicy::Everyone);
    let told = heard(&mut carol).await;
    let changes = told.iter().any(|message| {
        announced(message).is_some() || matches!(message, ServerMessage::LayoutChanged { .. })
    });
    assert!(!changes, "{told:?}");
    setup.server.shutdown().await;
}

/// F469: the right of a channel, set live, turns off the webcams it no
/// longer allows, leaves the shares alone and is asked to whoever turns
/// theirs on next; it does not exist on a text channel.
#[tokio::test]
async fn a_right_removed_turns_off_the_webcams() {
    let mut setup = setup().await;
    let mut alice = setup.member("alice").await;
    let lobby = alice.channel("salon");
    sit(&mut alice, lobby).await;
    sit(&mut setup.root, lobby).await;
    start_webcam(&mut alice).await.unwrap();
    start_webcam(&mut setup.root).await.unwrap();
    let share = ClientMessage::StartShare {
        source: ShareSource::Screen,
        audio: ShareAudio::Silent,
    };
    alice.ask(share).await.0.unwrap();

    set_webcam(&mut setup.root, lobby, SharePolicy::Admins)
        .await
        .unwrap();
    assert_eq!(webcam_lost(&mut alice).await, ShareStopReason::NotAllowed);
    assert_eq!(start_webcam(&mut alice).await, Err(ErrorCode::Forbidden));
    let state = welcomed(setup.address, "dave").await;
    assert_eq!(webcam_right(&state, "salon"), SharePolicy::Admins);
    assert_eq!((state.webcams.len(), state.shares.len()), (1, 1));

    set_webcam(&mut setup.root, lobby, SharePolicy::Nobody)
        .await
        .unwrap();
    let reason = webcam_lost(&mut setup.root).await;
    assert_eq!(reason, ShareStopReason::NotAllowed);
    set_webcam(&mut setup.root, lobby, SharePolicy::Everyone)
        .await
        .unwrap();
    start_webcam(&mut alice).await.unwrap();

    let text = alice.channel("texte");
    let on_text = set_webcam(&mut setup.root, text, SharePolicy::Admins).await;
    assert_eq!(on_text, Err(ErrorCode::InvalidState));
    let unknown = ChannelId::new(999).unwrap();
    let on_nothing = set_webcam(&mut setup.root, unknown, SharePolicy::Admins).await;
    assert_eq!(on_nothing, Err(ErrorCode::NotFound));
    setup.server.shutdown().await;
}

/// F469, F476: an admin demoted loses the webcam that only the admins may
/// send.
#[tokio::test]
async fn a_demotion_turns_off_the_webcam() {
    let mut setup = setup().await;
    let mut alice = setup.member("alice").await;
    let lobby = alice.channel("salon");
    set_webcam(&mut setup.root, lobby, SharePolicy::Admins)
        .await
        .unwrap();
    setup.role(&alice, Role::Admin).await;
    sit(&mut alice, lobby).await;
    start_webcam(&mut alice).await.unwrap();
    setup.role(&alice, Role::Member).await;
    assert_eq!(webcam_lost(&mut alice).await, ShareStopReason::NotAllowed);
    assert!(welcomed(setup.address, "dave").await.webcams.is_empty());
    setup.server.shutdown().await;
}

/// Limits told apart by their bitrate, with this number of webcams.
fn numbered(count: u64, kbps: u64) -> VideoLimits {
    VideoLimits {
        webcams_per_channel: WebcamsPerChannel::new(count).unwrap(),
        webcam_bitrate: WebcamBitrate::new(kbps).unwrap(),
        ..VideoLimits::default()
    }
}

/// F474, F475: two admins change the limits at the same moment, again and
/// again: the last limits announced are those a newcomer reads, and those
/// the relay holds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_changes_in_a_row_are_told_in_the_order_they_apply() {
    let mut setup = setup().await;
    let mut second = setup.member("second").await;
    setup.role(&second, Role::Admin).await;
    let mut bob = setup.member("bob").await;
    let mut alice = setup.member("alice").await;
    let lobby = alice.channel("salon");
    sit(&mut alice, lobby).await;
    sit(&mut bob, lobby).await;
    start_webcam(&mut alice).await.unwrap();
    for round in 0..25 {
        let (one, two) = (numbered(1, 500 + round), numbered(2, 1500 + round));
        // Each in turn is the first to ask.
        let (first, other) = if round % 2 == 0 {
            (one, two)
        } else {
            (two, one)
        };
        let answers = tokio::join!(set(&mut setup.root, first), set(&mut second, other));
        assert_eq!(answers, (Ok(()), Ok(())));
        let nickname = format!("passant{round}");
        let state = welcomed(setup.address, &nickname).await;
        let told = heard(&mut bob).await;
        let last = told.iter().filter_map(announced).next_back();
        assert_eq!(last, Some(state.video_limits), "round {round}: {told:?}");
        // The relay: alice alone fills a channel of one webcam.
        let started = start_webcam(&mut bob).await;
        if state.video_limits == two {
            started.unwrap();
            let stop = VideoRequest::StopWebcam {
                user_id: bob.user_id,
            };
            bob.ask(ClientMessage::Video(stop)).await.0.unwrap();
        } else {
            assert_eq!(started, Err(ErrorCode::WebcamLimitReached));
        }
    }
    setup.server.shutdown().await;
}

/// Sets `limits` one after the other, as fast as they are acknowledged.
async fn set_all(admin: &mut Session, limits: impl Iterator<Item = VideoLimits>) {
    for limits in limits {
        set(admin, limits).await.unwrap();
    }
}

/// F474: whoever connects while two admins change the limits never hears
/// limits older than those of their `welcome`, and ends on the last ones.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_newcomer_never_goes_back() {
    let mut setup = setup().await;
    let address = setup.address;
    let mut second = setup.member("second").await;
    setup.role(&second, Role::Admin).await;
    let mut bob = setup.member("bob").await;
    let arrivals = async {
        let mut sessions = Vec::new();
        for index in 0..40 {
            let nickname = format!("arrivant{index}");
            sessions.push(Session::open(address, &Client::new(), &nickname).await);
        }
        sessions
    };
    let (_, _, sessions) = tokio::join!(
        set_all(&mut setup.root, (500..560).map(|kbps| numbered(8, kbps))),
        set_all(&mut second, (1500..1560).map(|kbps| numbered(8, kbps))),
        arrivals,
    );
    let end = welcomed(address, "dernier").await.video_limits;
    // Each value is set once: bob, there all along, knows their order.
    let order: Vec<_> = heard(&mut bob).await.iter().filter_map(announced).collect();
    let rank = |limits: VideoLimits| order.iter().position(|told| *told == limits);
    for mut session in sessions {
        let first = session.server.video_limits;
        let told = heard(&mut session).await;
        let told: Vec<_> = told.iter().filter_map(announced).collect();
        assert_eq!(*told.last().unwrap_or(&first), end);
        let ranks: Vec<_> = [first]
            .iter()
            .chain(&told)
            .filter_map(|l| rank(*l))
            .collect();
        assert!(ranks.is_sorted(), "{} back: {ranks:?}", session.nickname);
    }
    setup.server.shutdown().await;
}
