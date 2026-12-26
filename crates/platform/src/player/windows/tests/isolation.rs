//! F537: what the page cannot do, asked from inside it.

use std::path::Path;
use std::time::Duration;

use disvoice_client_core::player::{PlayerShown, PlayerSurface as _};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, ICoreWebView2_2, ICoreWebView2_13,
};
use webview2_com::WebResourceRequestedEventHandler;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::core::{BOOL, Interface as _, w};

use super::super::SystemPlayer;
use super::super::start::{Component, text};
use super::bench::{Bench, FRAME, ask, click, press, pump_until};

const HERE: &str = "\"https://io.github.smbpunt.disvoice/\"";

fn opened(bench: &mut Bench) -> SystemPlayer {
    let player = bench.open(&Component::without_network()).unwrap();
    bench.wait_for_the_page();
    player
}

fn settle() {
    pump_until(|| false, Duration::from_secs(1));
}

#[test]
fn nothing_takes_the_place_of_the_page() {
    let mut bench = Bench::new();
    let player = opened(&mut bench);
    assert_eq!(ask(&player, "location.href"), HERE);
    ask(&player, "window.kept = 1; 0");
    for address in [
        "https://evil.example/",
        "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        "https://io.github.smbpunt.disvoice/other",
        "ms-settings:privacy",
    ] {
        ask(&player, &format!("location.href = '{address}'; 0"));
        settle();
        assert_eq!(ask(&player, "location.href"), HERE, "{address}");
        assert_eq!(ask(&player, "window.kept"), "1", "{address}");
    }
    ask(&player, "location.reload(); 0");
    settle();
    assert_eq!(ask(&player, "window.kept"), "1");
    assert_eq!(bench.browsed(), [] as [String; 0]);
}

/// A link clicked goes to the browser, one at a time; without a click,
/// nothing.
#[test]
fn a_window_is_never_opened_and_a_click_goes_to_the_browser() {
    let mut bench = Bench::new();
    let player = opened(&mut bench);
    let watch = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    ask(&player, &format!("window.open('{watch}'); 0"));
    settle();
    assert_eq!(bench.browsed(), [] as [String; 0]);

    click(&player, &format!("window.open('{watch}'); 0"));
    assert!(pump_until(
        || bench.browsed() == [watch],
        Duration::from_secs(20)
    ));
    settle();
    click(&player, "window.open('file:///C:/Windows/win.ini'); 0");
    settle();
    click(&player, "location.href = 'https://a.example/'; 0");
    assert!(pump_until(
        || bench.browsed() == [watch, "https://a.example/"],
        Duration::from_secs(20)
    ));
    assert_eq!(ask(&player, "location.href"), HERE);
}

/// Stands for YouTube in its frame, answered here: nothing is contacted.
fn pretend_youtube(player: &SystemPlayer, page: &'static str) {
    let web = player.stage.browser().unwrap().web;
    // SAFETY: plain calls, on the thread of the web view, with objects it keeps.
    unsafe {
        let maker = web.cast::<ICoreWebView2_2>().unwrap();
        let maker = maker.Environment().unwrap();
        let served = WebResourceRequestedEventHandler::create(Box::new(move |_, asked| {
            let asked = asked.unwrap();
            let address = text(|address| asked.Request()?.Uri(address))?;
            println!("served {address}");
            if address.starts_with("https://www.youtube.com/embed/") {
                let page = SHCreateMemStream(Some(page.as_bytes()));
                let kind = w!("Content-Type: text/html");
                let answer = maker.CreateWebResourceResponse(page.as_ref(), 200, w!("OK"), kind)?;
                asked.SetResponse(&answer)?;
            }
            Ok(())
        }));
        let site = w!("https://www.youtube.com/*");
        web.AddWebResourceRequestedFilter(site, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
            .unwrap();
        web.add_WebResourceRequested(&served, &mut 0).unwrap();
    }
}

/// A frame created by a click, as that of an advertisement after "play", does
/// not open the browser; a link clicked in it later does, and the player stays.
fn click_a_link_in_the_player(page: &'static str) {
    let mut bench = Bench::new();
    let mut player = opened(&mut bench);
    player.place(FRAME);
    player.show(PlayerShown::Shown);
    pretend_youtube(&player, page);
    click(
        &player,
        "window.f = document.createElement('iframe'); \
         f.src = 'https://www.youtube.com/embed/dQw4w9WgXcQ'; \
         f.loads = 0; f.onload = () => { f.loads += 1; }; \
         document.body.replaceChildren(f); 0",
    );
    let loads = || ask(&player, "f.loads");
    assert!(pump_until(|| loads() == "1", Duration::from_secs(20)));
    settle();
    assert_eq!(bench.browsed(), [] as [String; 0]);

    press(&player);
    let watch = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";
    assert!(pump_until(
        || bench.browsed() == [watch],
        Duration::from_secs(20)
    ));
    settle();
    assert_eq!(loads(), "1");
}

#[test]
fn a_link_clicked_in_the_player_leaves_it_in_place() {
    click_a_link_in_the_player(
        "<a style='position:fixed;inset:0' \
         href='https://www.youtube.com/watch?v=dQw4w9WgXcQ'>title</a>",
    );
}

#[test]
fn a_link_clicked_for_a_window_leaves_the_player_in_place() {
    click_a_link_in_the_player(
        "<a style='position:fixed;inset:0' target='_blank' \
         href='https://www.youtube.com/watch?v=dQw4w9WgXcQ'>title</a>",
    );
}

#[test]
fn neither_camera_nor_microphone_nor_screen() {
    let mut bench = Bench::new();
    let player = opened(&mut bench);
    for what in ["camera", "microphone", "display-capture", "geolocation"] {
        let allowed = format!("document.featurePolicy.allowsFeature('{what}')");
        assert_eq!(ask(&player, &allowed), "false", "{what}");
    }
    ask(
        &player,
        "navigator.mediaDevices.getUserMedia({ audio: true, video: true })\
         .then(() => { window.answer = 'given'; }, (e) => { window.answer = e.name; }); 0",
    );
    let answer = || ask(&player, "window.answer || ''");
    assert!(pump_until(|| answer() != "\"\"", Duration::from_secs(20)));
    assert_eq!(answer(), "\"NotAllowedError\"");
}

#[test]
fn no_file_is_downloaded() {
    let mut bench = Bench::new();
    let player = opened(&mut bench);
    let name = format!("disvoice-player-{}.txt", std::process::id());
    let script = format!(
        "var a = document.createElement('a'); a.download = '{name}'; \
         a.href = URL.createObjectURL(new Blob(['x'])); a.click(); 0"
    );
    click(&player, &script);
    pump_until(|| false, Duration::from_secs(3));
    let home = std::env::var_os("USERPROFILE").unwrap();
    let kept = Path::new(&home).join("Downloads").join(&name);
    assert!(!kept.exists());
}

/// Cookies and storage stay in memory: none of what the page keeps is in the
/// files of the folder, even while it is open.
#[test]
fn the_session_is_never_written() {
    const MARK: &str = "disvoice-mark-7f3a";
    let mut bench = Bench::new();
    let player = opened(&mut bench);
    let mut private = BOOL::default();
    // SAFETY: plain readings, on the thread of the web view.
    unsafe {
        let web: ICoreWebView2_13 = player.stage.browser().unwrap().web.cast().unwrap();
        let profile = web.Profile().unwrap();
        profile.IsInPrivateModeEnabled(&mut private).unwrap();
    }
    assert!(private.as_bool());

    let keep = format!(
        "localStorage.setItem('k', '{MARK}'); \
         document.cookie = 'k={MARK}; secure; max-age=86400'; document.cookie"
    );
    assert_eq!(ask(&player, &keep), format!("\"k={MARK}\""));
    // Longer than the delay of a browser before it writes.
    pump_until(|| false, Duration::from_secs(5));

    let mut files = Vec::new();
    list(bench.root(), &mut files);
    assert!(!files.is_empty());
    let wide: Vec<u8> = MARK.encode_utf16().flat_map(u16::to_le_bytes).collect();
    for file in &files {
        println!("{}", file.strip_prefix(bench.root()).unwrap().display());
        // Held by the browser: said, not read.
        let Ok(bytes) = std::fs::read(file) else {
            println!("  held");
            continue;
        };
        for mark in [MARK.as_bytes(), &wide] {
            let found = bytes.windows(mark.len()).any(|part| part == mark);
            assert!(!found, "{}", file.display());
        }
    }
}

fn list(folder: &Path, files: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.is_dir() {
            list(&path, files);
        } else {
            files.push(path);
        }
    }
}
