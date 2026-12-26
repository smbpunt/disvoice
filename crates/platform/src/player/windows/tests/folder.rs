//! F537: nothing is left on the disk.

use std::fs;
use std::time::Duration;

use super::super::folder::{DataFolder, remove_abandoned};
use super::super::start::Component;
use super::bench::{Bench, WAIT, pump_until};

#[test]
fn the_folder_goes_with_its_player() {
    let mut bench = Bench::new();
    let player = bench.open(&Component::without_network()).unwrap();
    bench.wait_for_the_page();
    assert_eq!(bench.folders().len(), 2, "a folder and its lock");
    drop(player);
    assert!(pump_until(|| bench.folders().is_empty(), WAIT));
}

/// Closed before the component even answered.
#[test]
fn a_player_closed_at_once_leaves_nothing_and_says_nothing() {
    let mut bench = Bench::new();
    drop(bench.open(&Component::without_network()).unwrap());
    assert!(pump_until(|| bench.folders().is_empty(), WAIT));
    assert_eq!(bench.heard(), []);
}

/// The next launch removes what a client that stopped too soon left, never
/// the folder of a player still open, here or in another client.
#[test]
fn an_abandoned_folder_goes_at_the_next_launch_alone() {
    let bench = Bench::new();
    let living = DataFolder::create(bench.root()).unwrap();
    let left = bench.root().join("1-0");
    fs::create_dir_all(left.join("EBWebView")).unwrap();
    fs::write(left.join("EBWebView").join("Local State"), "{}").unwrap();
    fs::write(bench.root().join("1-0.lock"), "").unwrap();
    // A lock or a folder alone: a removal cut short, a cleaner of the disk.
    fs::create_dir_all(bench.root().join("3-0").join("EBWebView")).unwrap();
    fs::write(bench.root().join("2-0.lock"), "").unwrap();

    remove_abandoned(bench.root());
    let mut there = bench.folders();
    there.sort();
    let lock = living.path().with_extension("lock");
    assert_eq!(there, [living.path().to_owned(), lock]);

    drop(living);
    assert!(pump_until(|| bench.folders().is_empty(), WAIT));
}

/// A folder that lost its lock does not take the place of a new one.
#[test]
fn a_name_already_taken_is_passed_over() {
    let bench = Bench::new();
    let taken = bench.root().join(format!("{}-0", std::process::id()));
    fs::create_dir_all(&taken).unwrap();
    let folder = DataFolder::create(bench.root()).unwrap();
    assert_ne!(folder.path(), taken);
    drop(folder);
}

#[test]
fn two_players_never_share_a_folder() {
    let bench = Bench::new();
    let first = DataFolder::create(bench.root()).unwrap();
    let second = DataFolder::create(bench.root()).unwrap();
    assert_ne!(first.path(), second.path());
    drop((first, second));
    pump_until(|| bench.folders().is_empty(), Duration::from_secs(5));
}
