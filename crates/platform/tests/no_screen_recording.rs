//! Disvoice never asks for "Screen Recording" on macOS (F449): the
//! system's picker is the only way to a screen or a window. The calls that
//! list or capture without it would make macOS ask: none may appear in the
//! code of the client.

use std::path::{Path, PathBuf};

/// Calls that ask for "Screen Recording", or need it.
const FORBIDDEN: &[&str] = &[
    // Listing the screens, windows and applications.
    "SCShareableContent::",
    "SCShareableContent;",
    "SCShareableContent,",
    "CGWindowListC",
    // Building a filter by hand, instead of taking the picker's.
    "SCContentFilter::create",
    "SCContentFilterBuilder",
    // Capturing without a stream on a picked filter.
    "SCScreenshotManager",
    "screenshot_manager",
    "CGDisplayStream",
    "CGDisplayCreateImage",
    // The request itself.
    "CGRequestScreenCaptureAccess",
];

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

#[test]
fn no_call_can_ask_for_screen_recording() {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for name in ["platform", "client", "client-core"] {
        rust_files(&crates.join(name).join("src"), &mut files);
    }
    assert!(
        files.iter().any(|file| file.ends_with("macos/picker.rs")),
        "the code of the picker is read"
    );
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for call in FORBIDDEN {
            assert!(!text.contains(call), "{call} in {}", file.display());
        }
    }
}
