//! `screencapturekit` needs the Swift runtime of the system (macOS); GPUI
//! needs its manifest on Windows, brought by its own feature.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo::rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
