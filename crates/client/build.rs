//! Sous macOS, le pont Swift de `screencapturekit` (partage d'écran, via
//! `disvoice-platform`) lie `libswift_Concurrency.dylib` par `@rpath` : sans
//! rpath vers `/usr/lib/swift`, le binaire s'arrête au chargement. Le
//! `build.rs` de `disvoice-platform` ne vaut que pour ses propres cibles ;
//! le client pose donc le même chemin sur les siennes.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
