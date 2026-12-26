//! Releases of `yt-dlp` that are refused (F550): the version in service stays,
//! and what is not proved to come from the project is never run.

mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::releases::{self, FakeSite, SIGNATURE, SUMS, archive, often, once, sign};
use common::updating::{
    FIRST, Program, SECOND, THIRD, degraded, has_no_sound, ready, with_the_first, works,
};
use common::{until, webm};
use disvoice_protocol::companion::CompanionFault;
use rustls::RootCertStore;

type Files = HashMap<String, Vec<u8>>;

/// A release with one thing wrong, never run.
async fn refused(what: &str, spoil: impl FnOnce(&mut Files)) {
    let site = with_the_first().await;
    let mut files = releases::release(releases::packed(SECOND, site.notes(), &works()));
    spoil(&mut files);
    site.show(SECOND, files);
    let program = Program::started(&site).await;
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
    assert!(!site.noted("ran").contains(SECOND), "{what}");
    assert_eq!(site.kept(), [FIRST, "in-service"], "{what}");
    // The one in service still works.
    assert_eq!(program.sound().await, webm::file(75), "{what}");
}

/// List of the sums, signed by `who`, of an archive that is not the real one.
fn replaced(files: &mut Files, who: &'static str) {
    let evil = releases::release(b"evil".to_vec());
    let signature = sign(who, &evil[SUMS]);
    files.extend(evil);
    files.insert(SIGNATURE.into(), signature);
}

/// F550, required: a wrong or missing signature.
#[tokio::test]
async fn a_release_without_the_right_signature_is_never_run() {
    refused("no signature", |files| {
        files.remove(SIGNATURE);
    })
    .await;
    refused("empty signature", |files| {
        files.insert(SIGNATURE.into(), Vec::new());
    })
    .await;
    refused("signature of something else", |files| {
        files.insert(SIGNATURE.into(), sign("project", b"something else"));
    })
    .await;
    refused("signed by someone else", |files| {
        let signature = sign("someone else", &files[SUMS]);
        files.insert(SIGNATURE.into(), signature);
    })
    .await;
    refused("another archive, signed by someone else", |files| {
        replaced(files, "someone else");
    })
    .await;
    refused("list changed", |files| {
        files.get_mut(SUMS).unwrap()[0] = b'1';
    })
    .await;
}

/// F550, required: a wrong or missing sum.
#[tokio::test]
async fn a_release_without_the_right_sum_is_never_run() {
    refused("no list", |files| {
        files.remove(SUMS);
    })
    .await;
    refused("archive not in the list", |files| {
        let sums = format!("{}  yt-dlp\n", "00".repeat(32)).into_bytes();
        files.insert(SIGNATURE.into(), sign("project", &sums));
        files.insert(SUMS.into(), sums);
    })
    .await;
    // Still readable, it would run and give a sound: only its sum is wrong.
    refused("archive with something before it", |files| {
        files.get_mut(archive()).unwrap().insert(0, b'x');
    })
    .await;
    refused("archive changed", |files| {
        *files.get_mut(archive()).unwrap().last_mut().unwrap() ^= 1;
    })
    .await;
    refused("archive cut short", |files| {
        files.get_mut(archive()).unwrap().pop();
    })
    .await;
    refused("no archive", |files| {
        files.remove(archive());
    })
    .await;
    // Everything is right, but no list is that long.
    refused("endless list", |files| {
        let mut sums = files[SUMS].clone();
        sums.resize((64 << 10) + 1, b'\n');
        files.insert(SIGNATURE.into(), sign("project", &sums));
        files.insert(SUMS.into(), sums);
    })
    .await;
    // The right signature and the right sum do not make it an archive.
    refused("not an archive", |files| replaced(files, "project")).await;
}

/// F550: an old release, really signed, under the name of a new one.
#[tokio::test]
async fn an_old_release_renamed_is_refused() {
    let site = with_the_first().await;
    let old = releases::packed("2025.01.01.000000", site.notes(), &works());
    site.show(SECOND, releases::release(old));
    let program = Program::started(&site).await;
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
    assert_eq!(site.kept(), [FIRST, "in-service"]);
}

/// F550: the site cannot bring back an older version, nor give a name that is
/// not one.
#[tokio::test]
async fn an_older_release_is_not_an_update() {
    let site = FakeSite::start().await;
    site.publish(SECOND, &works());
    Program::started(&site).await.becomes(ready(SECOND)).await;
    let asked = site.asked().len();
    site.publish(FIRST, &works());
    let program = Program::started(&site).await;
    until("looked", || site.asked().len() > asked).await;
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(site.asked()[asked..], ["latest"]);
    assert_eq!(program.health(), ready(SECOND));

    site.publish("../../2027.01.01.000000", &works());
    let program = Program::started(&site).await;
    let failed = degraded(Some(SECOND), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
}

/// F550: neither another origin than that of the files, nor plain HTTP, nor a
/// certificate nobody vouches for.
#[tokio::test]
async fn only_the_expected_hosts_are_contacted() {
    let other = FakeSite::start().await;
    other.publish(SECOND, &works());
    let site = with_the_first().await;
    site.publish(SECOND, &works());
    for origin in [other.origin(), &other.origin().replace("https", "http")] {
        site.send_from(origin);
        let program = Program::started(&site).await;
        let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
        program.becomes(failed).await;
    }
    assert!(other.asked().is_empty());

    let asked = site.asked().len();
    let mut program = Program::new();
    let updates = site.updates_with(&program.yt_dlp, once(), RootCertStore::empty());
    program.run(updates).await;
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
    assert_eq!(site.asked().len(), asked);
}

/// F550, required: without a sound where the version in service has one, the new
/// one is not used.
#[tokio::test]
async fn a_release_that_works_less_well_is_refused() {
    let site = with_the_first().await;
    site.publish(SECOND, &has_no_sound());
    let program = Program::started(&site).await;
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
    assert!(site.noted("ran").contains(SECOND));
    assert_eq!(site.kept(), [FIRST, "in-service"]);
    assert_eq!(program.sound().await, webm::file(75));
}

/// F550: a refused release is not downloaded over and over; the next one is.
#[tokio::test]
async fn a_refused_release_is_downloaded_once() {
    let site = with_the_first().await;
    let asked = site.asked().len();
    site.publish(SECOND, &has_no_sound());
    let mut program = Program::new();
    program.run(site.updates(&program.yt_dlp, often())).await;
    let count = |name: &str| site.asked()[asked..].iter().filter(|a| *a == name).count();
    until("looked again", || count("latest") > 3).await;
    assert_eq!(count(archive()), 1);
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    assert_eq!(program.health(), failed);
    site.publish(THIRD, &works());
    program.becomes(ready(THIRD)).await;
}

/// F550: one that does not even run is refused, whatever the other is worth.
#[tokio::test]
async fn a_release_that_does_not_run_is_refused() {
    let site = with_the_first().await;
    let packed = releases::pack("#!/bin/sh\necho 'Not for this machine' >&2\nexit 1\n");
    site.show(SECOND, releases::release(packed));
    let program = Program::started(&site).await;
    let failed = degraded(Some(FIRST), CompanionFault::UpdateFailed);
    program.becomes(failed).await;
    assert_eq!(site.kept(), [FIRST, "in-service"]);
}
