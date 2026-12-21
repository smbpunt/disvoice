//! F407: structure of the server code: no environment variable read in
//! `outbound/`, no `reqwest` and no pooled client of `hyper-util`.

use std::fs;
use std::path::{Path, PathBuf};

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// F407: `outbound/` reads no environment variable (its unit tests, under
/// `outbound/tests/`, start a child process with proxy variables).
#[test]
fn outbound_reads_no_environment_variable() {
    let outbound = root().join("src/outbound");
    let mut files = Vec::new();
    sources(&outbound, &mut files);
    let tests = outbound.join("tests");
    files.retain(|path| !path.starts_with(&tests));
    assert!(files.len() >= 8, "{files:?}");
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for word in [
            "std::env",
            "env::var",
            "var_os",
            "env::vars",
            "env::args",
            "dotenv",
        ] {
            assert!(!text.contains(word), "{} contains {word}", path.display());
        }
    }
}

/// F407: neither `reqwest` nor the pooled client of `hyper-util` in the
/// server.
#[test]
fn the_server_has_no_proxying_or_pooled_client() {
    let manifest = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("reqwest"));
    assert!(!manifest.contains("client-legacy"));
    let hyper_util = manifest
        .lines()
        .find(|line| line.starts_with("hyper-util"))
        .unwrap();
    assert_eq!(
        hyper_util,
        r#"hyper-util = { workspace = true, features = ["tokio"] }"#
    );
    let mut files = Vec::new();
    sources(&root().join("src"), &mut files);
    for path in files {
        let text = fs::read_to_string(&path).unwrap();
        for word in ["reqwest", "hyper_util::client", "client::legacy"] {
            assert!(!text.contains(word), "{} contains {word}", path.display());
        }
    }
}
