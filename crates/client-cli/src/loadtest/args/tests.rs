//! Which videos the arguments ask for, and those they refuse.

use clap::Parser;

use super::*;

#[derive(Debug, Parser)]
struct Line {
    #[command(flatten)]
    args: LoadtestArgs,
}

fn parse(line: &str) -> Result<LoadtestArgs, String> {
    let words = ["loadtest"].into_iter().chain(line.split_whitespace());
    let line = Line::try_parse_from(words).map_err(|error| error.to_string())?;
    line.args.check().map_err(|error| error.to_string())?;
    Ok(line.args)
}

#[test]
fn the_shares_depend_on_the_kind_of_test() {
    let shares = |line: &str| parse(line).unwrap().video.shares();
    assert!(!parse("host:1").unwrap().video.any());
    assert_eq!(shares("host:1 --screen"), 3);
    assert_eq!(shares("host:1 --screen --shares 1"), 1);
    assert_eq!(shares("host:1 --webcams 16"), 0);
    assert_eq!(shares("host:1 --webcams 16 --shares 3"), 3);
}

#[test]
fn impossible_videos_are_refused() {
    for line in [
        "host:1 --clients 0",
        "host:1 --screen --webcams 4",
        "host:1 --shares 2",
        "host:1 --screen --watchers 2",
        "host:1 --webcams 4 --viewers-per-share 2",
        "host:1 --webcams 0",
        "host:1 --webcams 2 --seconds 5 --watch-after 5",
        "host:1 --webcams 17",
        "host:1 --webcams 8 --shares 4",
        "host:1 --webcams 2 --shares 3",
        "host:1 --webcams 2 --slow-watchers 2",
        "host:1 --webcams 2 --light --change-every 5",
    ] {
        assert!(parse(line).is_err(), "{line}");
    }
}

#[test]
fn a_slow_connection_may_cost_one_keyframe_every_two_seconds() {
    let most = |line: &str| parse(line).unwrap().video.max_extra_keyframes(30);
    let slow = "host:1 --webcams 2 --slow-watchers 1";
    assert_eq!(most(slow), Some(16));
    assert_eq!(most("host:1 --webcams 2"), None);
    assert_eq!(most(&format!("{slow} --keyframes-every 5")), None);
    assert_eq!(most(&format!("{slow} --change-every 5")), None);
}
