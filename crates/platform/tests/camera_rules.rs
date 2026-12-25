//! Rules of the camera that no unit test can hold, read in the code and in the
//! `Info.plist` of the macOS bundle: a camera is asked for and turned on in one
//! place each, reached by opening it only (F449, F453, F486), and
//! gestures trigger no effect (F488).

use std::path::{Path, PathBuf};

/// Calls that ask the user for the access or turn a camera on, and the only
/// file of `crates` that has them.
const RESERVED: &[(&str, &str)] = &[
    (
        "requestAccessForMediaType",
        "platform/src/camera/macos/access.rs",
    ),
    // Creating an input asks for the access, if it was never asked.
    (
        "deviceInputWithDevice_error",
        "platform/src/camera/macos/capture.rs",
    ),
    ("startRunning", "platform/src/camera/macos/capture.rs"),
    (
        "ActivateObject::<IMFMediaSource>",
        "platform/src/camera/windows/devices.rs",
    ),
    // The first request starts the camera.
    (".ReadSample(", "platform/src/camera/windows/stream.rs"),
];

fn crates() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

fn rust_files(folder: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            rust_files(&path, files);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            files.push(path);
        }
    }
}

/// F453: neither the list nor the access read can open a camera.
#[test]
fn a_camera_is_asked_for_and_turned_on_in_one_place() {
    let mut files = Vec::new();
    for name in ["platform", "client", "client-core"] {
        rust_files(&crates().join(name).join("src"), &mut files);
    }
    for (call, home) in RESERVED {
        let holds = |file: &&PathBuf| std::fs::read_to_string(file).unwrap().contains(call);
        let found: Vec<_> = files.iter().filter(holds).collect();
        assert_eq!(found, [&crates().join(home)], "{call}");
    }
}

/// What follows the key `key` in the `Info.plist` of the bundle.
fn value_of(key: &str) -> String {
    let plist = crates().join("client/macos/Info.plist");
    let plist = std::fs::read_to_string(plist).unwrap();
    let (_, after) = plist.split_once(&format!("<key>{key}</key>")).unwrap();
    after.trim_start().lines().next().unwrap().to_owned()
}

/// F488: no balloons nor confetti, unless the user wants them.
#[test]
fn gestures_in_front_of_the_camera_trigger_nothing() {
    let gestures = value_of("NSCameraReactionEffectGesturesEnabledDefault");
    assert_eq!(gestures, "<false/>");
}

/// F449: without this text, macOS ends the application when it asks for the
/// camera.
#[test]
fn the_question_of_the_system_says_what_the_camera_is_for() {
    let text = value_of("NSCameraUsageDescription");
    let text = text.strip_prefix("<string>").unwrap();
    assert!(text.strip_suffix("</string>").unwrap().contains("caméra"));
}
