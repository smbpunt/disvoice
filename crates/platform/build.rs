//! `screencapturekit` ships a Swift bridge. Nearly all of the system Swift
//! libraries are linked to it by absolute path (`/usr/lib/swift/…`), except
//! `libswift_Concurrency.dylib`, which is linked through `@rpath`: without an
//! rpath to `/usr/lib/swift`, the executable stops at load time ("Library not
//! loaded: @rpath/libswift_Concurrency.dylib", checked on this crate's
//! tests). The `rustc-link-arg`s of a build script only apply to the targets
//! of its own package: this reminder serves this crate's tests (macOS,
//! `share` feature only). The client binary must set the same rpath on its
//! side (T31).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let macos = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if macos && std::env::var_os("CARGO_FEATURE_SHARE").is_some() {
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
