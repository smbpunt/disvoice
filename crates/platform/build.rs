//! `screencapturekit` embarque un pont Swift. Les bibliothèques Swift du
//! système y sont presque toutes liées par chemin absolu (`/usr/lib/swift/…`),
//! sauf `libswift_Concurrency.dylib`, liée par `@rpath` : sans rpath vers
//! `/usr/lib/swift`, l'exécutable s'arrête au chargement (« Library not
//! loaded: @rpath/libswift_Concurrency.dylib », vérifié sur les tests de ce
//! crate). Les `rustc-link-arg` d'un script de compilation ne valent que
//! pour les cibles de son propre paquet : ce rappel sert aux tests de ce
//! crate (macOS, feature `share` seulement). Le binaire du client doit poser
//! le même rpath de son côté (T31).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let macos = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos");
    if macos && std::env::var_os("CARGO_FEATURE_SHARE").is_some() {
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
}
