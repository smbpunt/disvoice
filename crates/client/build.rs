//! Build script of the client.
//!
//! On macOS, the Swift bridge of `screencapturekit` (screen share, via
//! `disvoice-platform`) links `libswift_Concurrency.dylib` through `@rpath`: without
//! an rpath to `/usr/lib/swift`, the binary stops at load time. The
//! `build.rs` of `disvoice-platform` only applies to its own targets;
//! the client therefore sets the same path on its own.
//!
//! "About" (F147) shows the commit and the build date:
//! `DISVOICE_COMMIT` (`git rev-parse --short=7 HEAD`, "inconnu" without git
//! or repository, for example from a source archive) and `DISVOICE_BUILT_AT` (UTC date,
//! `YYYY-MM-DD HH:MM UTC`). The script reruns when `HEAD` moves.
//!
//! On Windows, the application icon (F163) is embedded in the exe
//! (`windows/disvoice.rc`), next to the manifest that GPUI already embeds.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> Result<(), embed_resource::CompilationResult> {
    println!("cargo:rerun-if-changed=build.rs");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift"),
        Ok("windows") => embed_windows_resources()?,
        _ => {}
    }
    // `--short=7` may return longer output to resolve an ambiguity: we keep
    // 7 characters.
    let commit = git(&["rev-parse", "--short=7", "HEAD"])
        .map(|commit| commit.chars().take(7).collect::<String>())
        .unwrap_or_else(|| "inconnu".to_owned());
    println!("cargo:rustc-env=DISVOICE_COMMIT={commit}");
    println!("cargo:rustc-env=DISVOICE_BUILT_AT={}", built_at());
    watch_head();
    Ok(())
}

/// Compiles `windows/disvoice.rc` (icon) and links it into the exe. Required like the
/// GPUI manifest: without a resource compiler, the build
/// fails instead of producing an exe without an icon.
fn embed_windows_resources() -> Result<(), embed_resource::CompilationResult> {
    println!("cargo:rerun-if-changed=windows/disvoice.rc");
    println!("cargo:rerun-if-changed=assets/app-icon/disvoice.ico");
    embed_resource::compile("windows/disvoice.rc", embed_resource::NONE).manifest_required()
}

/// Output of a git command, without trailing newline; `None` without git,
/// outside a repository or on failure.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Reruns the script when `HEAD` moves: `HEAD` itself (branch
/// change, or commit on a detached `HEAD`) and `logs/HEAD`, the log of
/// `HEAD` movements, extended on every commit, even on a branch.
/// git provides the paths, worktrees included. Only existing files
/// are watched: cargo treats a missing file as always modified,
/// which would rerun the script, and the date, on every build.
fn watch_head() {
    for reference in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", reference])
            && let Ok(path) = std::fs::canonicalize(path)
        {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

/// UTC date and time of the build, `YYYY-MM-DD HH:MM UTC`.
fn built_at() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    let days = i64::try_from(seconds / 86_400).unwrap_or(0);
    let minutes = seconds % 86_400 / 60;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        minutes / 60,
        minutes % 60
    )
}

/// Calendar day (Gregorian) from a number of days since 1970-01-01
/// (algorithm "civil_from_days" by Howard Hinnant).
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}
