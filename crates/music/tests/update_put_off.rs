//! Updates of `yt-dlp` while YouTube refuses this machine (F550, F564): a
//! release is tried later, and nothing is held against it.

mod common;

use std::time::Duration;

use common::clock::later;
use common::releases::{FakeSite, archive, often};
use common::updating::{FIRST, Program, SECOND, ready, with_the_first, works};
use common::yt_dlp::{fails, plays};
use common::{until, webm};
use disvoice_music::Extractor;
use disvoice_protocol::VideoId;
use disvoice_protocol::companion::CompanionFailure;

const WAIT: Duration = Duration::from_secs(600);

/// One that YouTube refuses as long as `refused` is there, and that notes
/// each time it asks something.
fn refused_at_times(version: &str) -> String {
    let refusal = fails("[youtube] a: Sign in to confirm you are not a bot");
    format!(
        "echo {version} >>\"$notes/asked\"\n\
         if [ -e \"$notes/refused\" ]; then\n{refusal}fi\n{}",
        works()
    )
}

fn refuse(site: &FakeSite, refused: bool) {
    let path = site.notes().join("refused");
    if refused {
        std::fs::write(path, "").unwrap();
    } else {
        std::fs::remove_file(path).unwrap();
    }
}

/// Requests that left for YouTube so far.
fn asked(site: &FakeSite) -> usize {
    site.noted("asked").lines().count()
}

fn downloads(site: &FakeSite) -> usize {
    site.asked()
        .iter()
        .filter(|name| *name == archive())
        .count()
}

fn looks(site: &FakeSite) -> usize {
    site.asked().iter().filter(|name| *name == "latest").count()
}

/// The program looks at the site a few times more.
async fn looked_again(site: &FakeSite) {
    let before = looks(site);
    until("looked again", || looks(site) >= before + 3).await;
}

fn is_refused(program: &Program) -> bool {
    program.yt_dlp.refusal().left().is_some()
}

/// Its first version is in service, and YouTube then refuses the machine.
async fn refused_program(site: &FakeSite) -> Program {
    site.publish(FIRST, &refused_at_times(FIRST));
    let mut program = Program::new();
    program.run(site.updates(&program.yt_dlp, often())).await;
    program.becomes(ready(FIRST)).await;
    until("cleaned", || site.kept() == [FIRST, "in-service"]).await;
    refuse(site, true);
    program
}

/// F564, required: during the wait after a refused request, a release is
/// neither downloaded nor tried. It is afterwards, not having been refused.
#[tokio::test]
async fn a_release_is_not_tried_during_the_wait() {
    let site = FakeSite::start().await;
    let program = refused_program(&site).await;
    let video = VideoId::new("aaaaaaaaaaa").unwrap();
    program.yt_dlp.describe(&video).await.unwrap_err();
    assert!(is_refused(&program));
    let before = (asked(&site), downloads(&site));
    site.publish(SECOND, &refused_at_times(SECOND));
    // A new look, as if a day had passed, the wait still going on.
    let mut updates = Program::new();
    updates.run(site.updates(&program.yt_dlp, often())).await;
    looked_again(&site).await;
    assert_eq!((asked(&site), downloads(&site)), before);
    assert!(!site.noted("ran").contains(SECOND));
    // Not a failed update.
    assert_eq!(program.health(), ready(FIRST));

    refuse(&site, false);
    later(WAIT).await;
    program.becomes(ready(SECOND)).await;
    assert_eq!(downloads(&site), before.1 + 1);
}

/// F564, required: refused in the middle of a trial, the release is put off,
/// and the requests of the members wait too.
#[tokio::test]
async fn a_trial_that_is_refused_puts_the_release_off() {
    let site = FakeSite::start().await;
    let program = refused_program(&site).await;
    let before = asked(&site);
    site.publish(SECOND, &refused_at_times(SECOND));
    let mut updates = Program::new();
    updates.run(site.updates(&program.yt_dlp, often())).await;
    until("refused", || is_refused(&program)).await;
    looked_again(&site).await;
    // The new one asked once, and the old one was not even tried.
    assert_eq!(asked(&site), before + 1);
    assert!(site.noted("asked").trim_end().ends_with(SECOND));
    assert_eq!(program.health(), ready(FIRST));
    assert_eq!(site.kept(), [FIRST, "in-service"]);
    let video = VideoId::new("aaaaaaaaaaa").unwrap();
    let answer = program.yt_dlp.describe(&video).await;
    assert!(matches!(
        answer,
        Err(CompanionFailure::AddressRefused { .. })
    ));
    assert_eq!(asked(&site), before + 1);

    refuse(&site, false);
    later(WAIT).await;
    program.becomes(ready(SECOND)).await;
}

/// F550, F564: the new version has no sound, and YouTube refuses the machine
/// when the old one is tried: nothing says which one is better.
#[tokio::test]
async fn an_unfinished_comparison_refuses_nothing() {
    let site = FakeSite::start().await;
    let program = refused_program(&site).await;
    let silent =
        plays("echo 'ERROR: something new' >&2; exit 1", "").replace("$here/tries", "$notes/tries");
    let silent_once = format!("if [ -e \"$notes/refused\" ]; then\n{silent}\nfi\n");
    let describes = refused_at_times(SECOND).replace("$notes/refused", "$notes/never");
    site.publish(SECOND, &format!("{silent_once}{describes}"));
    let mut updates = Program::new();
    updates.run(site.updates(&program.yt_dlp, often())).await;
    until("refused", || is_refused(&program)).await;
    assert!(site.noted("asked").trim_end().ends_with(FIRST));
    looked_again(&site).await;
    assert_eq!(program.health(), ready(FIRST));
    refuse(&site, false);
    later(WAIT).await;
    program.becomes(ready(SECOND)).await;
}

/// F564: without any `yt-dlp`, the first one is put in service during the wait,
/// and asks nothing before its end.
#[tokio::test]
async fn the_first_version_does_not_wait_for_its_trial() {
    let site = FakeSite::start().await;
    site.publish(FIRST, &refused_at_times(FIRST));
    refuse(&site, true);
    let program = Program::started(&site).await;
    program.becomes(ready(FIRST)).await;
    assert!(is_refused(&program));
    assert_eq!(asked(&site), 1);
    refuse(&site, false);
    later(WAIT).await;
    assert_eq!(program.sound().await, webm::file(75));
}

/// The tools of this file work: without a refusal, the release is taken.
#[tokio::test]
async fn a_release_is_taken_when_nothing_is_refused() {
    let site = with_the_first().await;
    site.publish(SECOND, &refused_at_times(SECOND));
    Program::started(&site).await.becomes(ready(SECOND)).await;
}
