//! `yt-dlp` kept up to date from a fake site (F550): when it is replaced, and
//! what that never disturbs.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::releases::{FakeSite, SIGNATURE, SUMS, archive, often, once};
use common::updating::{
    DESCRIBES, FIRST, Program, SECOND, THIRD, degraded, has_no_sound, missing, ready,
    with_the_first, works,
};
use common::yt_dlp::{fails, plays};
use common::{soon, until, webm};
use disvoice_music::Extractor;
use disvoice_protocol::VideoId;
use disvoice_protocol::companion::CompanionFault;
use tokio::sync::mpsc;

/// F546, F550: at the first start there is none, which is said; it is then
/// downloaded, checked, tried on the witness and used.
#[tokio::test]
async fn the_first_one_is_downloaded() {
    let site = FakeSite::start().await;
    site.publish(FIRST, &works());
    let mut program = Program::new();
    let mut updates = site.updates(&program.yt_dlp, once());
    updates.start().await;
    assert_eq!(program.health(), missing());
    program.run(updates).await;
    program.becomes(ready(FIRST)).await;
    assert_eq!(site.asked(), ["latest", SUMS, SIGNATURE, archive()]);
    assert_eq!(program.sound().await, webm::file(75));
    until("cleaned", || site.kept() == [FIRST, "in-service"]).await;
}

/// F550: found again at the next start; the last release being there, nothing
/// else is downloaded.
#[tokio::test]
async fn a_restart_downloads_nothing() {
    let site = with_the_first().await;
    let asked = site.asked().len();
    let mut program = Program::new();
    let mut updates = site.updates(&program.yt_dlp, once());
    updates.start().await;
    assert_eq!(program.health(), ready(FIRST));
    assert_eq!(site.asked().len(), asked);
    program.run(updates).await;
    until("looked", || site.asked().len() > asked).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(site.asked()[asked..], ["latest"]);
}

/// F550: two versions stay on the disk, the last one in service.
#[tokio::test]
async fn a_new_release_takes_the_place_of_the_old_one() {
    let site = with_the_first().await;
    for version in [SECOND, THIRD] {
        site.publish(version, &works());
        Program::started(&site).await.becomes(ready(version)).await;
    }
    let program = Program::started(&site).await;
    program.becomes(ready(THIRD)).await;
    until("cleaned", || site.kept() == [SECOND, THIRD, "in-service"]).await;
}

/// F550: when no version gives the sound of the witness, the last one has more
/// chances. What is wrong stays said.
#[tokio::test]
async fn no_better_and_no_worse_the_last_release_is_used() {
    let site = FakeSite::start().await;
    site.publish(FIRST, &has_no_sound());
    let mut program = Program::new();
    program.run(site.updates(&program.yt_dlp, often())).await;
    program.becomes(ready(FIRST)).await;
    let video = VideoId::new("aaaaaaaaaaa").unwrap();
    for _ in 0..3 {
        let (parts, _received) = mpsc::channel(4);
        program.yt_dlp.sound(&video, parts).await.unwrap_err();
    }
    let broken = |version| degraded(Some(version), CompanionFault::ExtractorBroken);
    assert_eq!(program.health(), broken(FIRST));
    site.publish(SECOND, &has_no_sound());
    program.becomes(broken(SECOND)).await;
}

/// F550: three failures in a row, and a new version is looked for without
/// waiting for the next day. Here it repairs everything.
#[tokio::test]
async fn three_failures_look_for_a_new_version() {
    let site = FakeSite::start().await;
    let broken = format!(
        "if [ -e \"$notes/broken\" ]; then\n{}fi\n{}",
        fails("something new"),
        works()
    );
    site.publish(FIRST, &broken);
    let mut program = Program::new();
    program.run(site.updates(&program.yt_dlp, often())).await;
    program.becomes(ready(FIRST)).await;
    until("cleaned", || site.kept().len() == 2).await;
    let asked = site.asked().len();
    site.publish(SECOND, &works());
    std::fs::write(site.notes().join("broken"), "").unwrap();
    let video = VideoId::new("aaaaaaaaaaa").unwrap();
    for _ in 0..2 {
        program.yt_dlp.describe(&video).await.unwrap_err();
    }
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(site.asked().len(), asked);
    program.yt_dlp.describe(&video).await.unwrap_err();
    program.becomes(ready(SECOND)).await;
}

/// F546, F550: a site that comes back clears the failure.
#[tokio::test]
async fn a_failure_is_forgotten_once_it_works_again() {
    let site = FakeSite::start().await;
    site.show(FIRST, HashMap::new());
    let mut program = Program::new();
    program.run(site.updates(&program.yt_dlp, often())).await;
    until("looked again", || site.asked().len() > 4).await;
    assert_eq!(program.health(), missing());
    site.publish(FIRST, &works());
    program.becomes(ready(FIRST)).await;

    program.stop();
    site.show(SECOND, HashMap::new());
    program.run(site.updates(&program.yt_dlp, often())).await;
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
    site.publish(FIRST, &works());
    program.becomes(ready(FIRST)).await;
}

/// F550, required: the music in progress ends with the version that started it;
/// the next one uses the new version.
#[tokio::test]
async fn an_update_does_not_cut_the_music() {
    let site = FakeSite::start().await;
    let slow = "/bin/cat \"$here/_internal/sound\"\n\
        [ -e \"$notes/slow\" ] || exit 0\n\
        echo >\"$notes/started\"\n\
        while [ ! -e \"$notes/release\" ]; do /bin/sleep 0.05; done\n\
        /bin/cat \"$here/_internal/sound\"";
    let slow = plays(slow, DESCRIBES).replace("$here/tries", "$notes/tries");
    site.publish(FIRST, &slow);
    let program = Program::started(&site).await;
    program.becomes(ready(FIRST)).await;
    std::fs::write(site.notes().join("slow"), "").unwrap();
    let music = async {
        let music = soon("the music ends", program.sound()).await;
        assert_eq!(music, webm::file(75).repeat(2));
    };
    let update = async {
        until("started", || !site.noted("started").is_empty()).await;
        site.publish(SECOND, &works());
        // The updates of the same extractor, a day later.
        let mut later = Program::new();
        later.run(site.updates(&program.yt_dlp, once())).await;
        program.becomes(ready(SECOND)).await;
        std::fs::write(site.notes().join("release"), "").unwrap();
    };
    tokio::join!(music, update);
    let ran = site.noted("ran").lines().filter(|v| *v == SECOND).count();
    assert_eq!(program.sound().await, webm::file(75));
    until("the new one was used", || {
        site.noted("ran").lines().filter(|v| *v == SECOND).count() > ran
    })
    .await;
}

/// F550: a version that no longer runs leaves its place to the previous one,
/// at the next start and without the site; then it is repaired.
#[tokio::test]
async fn a_damaged_version_leaves_its_place_to_the_previous_one() {
    let site = with_the_first().await;
    site.publish(SECOND, &works());
    Program::started(&site).await.becomes(ready(SECOND)).await;
    let name = archive().trim_end_matches(".zip");
    let executable = site.versions().join(SECOND).join(name);
    std::fs::write(&executable, "").unwrap();
    let mut program = Program::new();
    let mut updates = site.updates(&program.yt_dlp, once());
    updates.start().await;
    assert_eq!(program.health(), ready(FIRST));
    program.run(updates).await;
    program.becomes(ready(SECOND)).await;
    until("cleaned", || site.kept() == [FIRST, SECOND, "in-service"]).await;
}

/// F550: when no version starts, an older release is still not accepted, and
/// the next one does not push out the newest of those on the disk.
#[tokio::test]
async fn versions_that_do_not_start_still_count() {
    let site = FakeSite::start().await;
    site.publish(SECOND, &works());
    Program::started(&site).await.becomes(ready(SECOND)).await;
    let name = archive().trim_end_matches(".zip");
    std::fs::write(site.versions().join(SECOND).join(name), "").unwrap();
    let asked = site.asked().len();
    site.publish(FIRST, &works());
    let mut program = Program::new();
    program.run(site.updates(&program.yt_dlp, often())).await;
    until("looked twice", || site.asked().len() > asked + 1).await;
    assert!(!site.asked()[asked..].iter().any(|name| name != "latest"));
    assert_eq!(program.health(), missing());
    site.publish(THIRD, &works());
    program.becomes(ready(THIRD)).await;
    program.stop();
    // Opened again: what is not kept is gone by then.
    drop(site.updates(&program.yt_dlp, once()));
    assert_eq!(site.kept(), [SECOND, THIRD, "in-service"]);
}
