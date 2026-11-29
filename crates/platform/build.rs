//! `screencapturekit` embarque un pont Swift : les binaires qui en dépendent
//! doivent trouver le runtime Swift du système. Les `rustc-link-arg` du
//! script de `screencapturekit` ne valent que pour ses propres cibles, d'où
//! ce rappel ici (macOS seulement).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
