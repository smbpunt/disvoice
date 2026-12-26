//! The player with the real WebView2, in a window of ours. Its browser is cut
//! from the network: YouTube is never contacted.

mod bench;
mod folder;
mod isolation;
mod window;

use disvoice_client_core::player::{PlayerError, PlayerHost as _};

use super::SystemPlayerHost;
use super::start::Component;
use bench::Bench;

/// The runners have it, as any Windows 11.
#[test]
fn the_component_of_the_system_is_there() {
    assert_eq!(SystemPlayerHost.support(), Ok(()));
}

/// F538: a component that is missing is said so, and the window, the disk and
/// the rest of the client are left as they were.
#[test]
fn a_missing_component_is_a_reason_and_nothing_else() {
    let mut bench = Bench::new();
    let nowhere = bench.root().join("no-webview2-here");
    let missing = Component::in_folder(nowhere);
    assert_eq!(missing.check(), Err(PlayerError::Missing));
    assert_eq!(bench.open(&missing).err(), Some(PlayerError::Missing));
    assert_eq!(bench.folders(), [] as [std::path::PathBuf; 0]);
    // The same window then takes a player.
    let player = bench.open(&Component::without_network()).unwrap();
    bench.wait_for_the_page();
    drop(player);
}

/// F526, F530: GPUI leaves room for a player from its very start.
#[test]
fn the_drawing_of_gpui_is_chosen_at_the_start() {
    crate::player::prepare();
    let chosen = std::env::var(super::PLAIN_DRAWING);
    assert_eq!(chosen.as_deref(), Ok("1"));
}
