use clap::Parser;

use super::*;
use crate::loadtest::args::LoadtestArgs;

#[derive(Parser)]
struct Line {
    #[command(flatten)]
    args: LoadtestArgs,
}

const ME: u64 = 1;
const SPEAKER: u64 = 2;
const FRAMES: u64 = 3;

fn user(id: u64) -> UserId {
    UserId::new(id).unwrap()
}

/// Listener `ME` of a channel, before the warm-up.
fn listener() -> ClientState {
    let args = Line::parse_from(["loadtest"]).args;
    let plan = ClientPlan {
        index: 0,
        channel: ChannelId::new(1).unwrap(),
        bitrate: Bitrate::from_kbps(64).unwrap(),
        part: Part::Listener,
        screen: ScreenPart::default(),
        music: MusicPart::Hears,
    };
    let screen = ClientScreen::new(plan.screen, ScreenSettings::of(&args), user(ME));
    ClientState::new(plan, user(ME), screen, FRAMES)
}

/// Warm-up where `SPEAKER` is the only one to speak in the channel.
fn warm_up() -> Phase {
    let speakers = Speakers::from([(ChannelId::new(1).unwrap(), vec![user(SPEAKER)])]);
    Phase::WarmUp(Arc::new(Roster {
        speakers,
        ..Roster::default()
    }))
}

fn frame(sender: u64, sequence: u64) -> Vec<u8> {
    let header = Header {
        sender,
        sequence,
        sent_at_us: 0,
    };
    synthetic::encode(header, 64)
}

#[test]
fn a_frame_that_outruns_the_warm_up_is_from_an_expected_speaker() {
    let (publish, mut phase) = watch::channel(Phase::Joining);
    let mut client = listener();
    publish.send_replace(warm_up());
    let warm = frame(SPEAKER, WARMUP_FLAG);
    assert!(client.hear(user(SPEAKER), &warm, &mut phase).unwrap());
    assert_eq!(client.stats.counts().misattributed, 0);
    // The phase is taken once, and the client is ready once.
    assert!(!phase.has_changed().unwrap());
    assert!(!client.hear(user(SPEAKER), &warm, &mut phase).unwrap());
}

#[test]
fn a_frame_from_someone_else_stays_misattributed() {
    let (publish, mut phase) = watch::channel(Phase::Joining);
    let mut client = listener();
    // Nothing published: nobody is expected yet.
    let early = frame(SPEAKER, WARMUP_FLAG);
    assert!(!client.hear(user(SPEAKER), &early, &mut phase).unwrap());
    assert_eq!(client.stats.counts().misattributed, 1);
    publish.send_replace(warm_up());
    // Speaker of another channel, then sender other than that of the track.
    let stranger = frame(9, WARMUP_FLAG);
    assert!(!client.hear(user(9), &stranger, &mut phase).unwrap());
    assert!(!client.hear(user(SPEAKER), &stranger, &mut phase).unwrap());
    assert_eq!(client.stats.counts().misattributed, 3);
}

#[test]
fn the_frame_that_meets_the_end_is_counted() {
    let (publish, mut phase) = watch::channel(warm_up());
    let mut client = listener();
    client.follow(&mut phase);
    publish.send_replace(Phase::Measure);
    let first = frame(SPEAKER, 0);
    client.hear(user(SPEAKER), &first, &mut phase).unwrap();
    publish.send_replace(Phase::Done);
    let last = frame(SPEAKER, 1);
    client.hear(user(SPEAKER), &last, &mut phase).unwrap();
    // `run` stops on this phase, which `changed` will not report again.
    assert!(matches!(client.phase, Phase::Done));
    assert_eq!(client.stats.counts().received, 2);
}
