//! Script de construction du client.
//!
//! Sous macOS, le pont Swift de `screencapturekit` (partage d'écran, via
//! `disvoice-platform`) lie `libswift_Concurrency.dylib` par `@rpath` : sans
//! rpath vers `/usr/lib/swift`, le binaire s'arrête au chargement. Le
//! `build.rs` de `disvoice-platform` ne vaut que pour ses propres cibles ;
//! le client pose donc le même chemin sur les siennes.
//!
//! « À propos » (F147) affiche le commit et la date de construction :
//! `DISVOICE_COMMIT` (`git rev-parse --short=7 HEAD`, « inconnu » sans git
//! ni dépôt, par exemple depuis une archive des sources) et `DISVOICE_BUILT_AT` (date UTC,
//! `AAAA-MM-JJ HH:MM UTC`). Le script est relancé quand `HEAD` bouge.
//!
//! Sous Windows, l'icône de l'application (F163) est embarquée dans l'exe
//! (`windows/disvoice.rc`), à côté du manifeste que GPUI embarque déjà.

use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() -> Result<(), embed_resource::CompilationResult> {
    println!("cargo:rerun-if-changed=build.rs");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift"),
        Ok("windows") => embed_windows_resources()?,
        _ => {}
    }
    // `--short=7` peut rendre plus long pour lever une ambiguïté : on garde
    // 7 caractères.
    let commit = git(&["rev-parse", "--short=7", "HEAD"])
        .map(|commit| commit.chars().take(7).collect::<String>())
        .unwrap_or_else(|| "inconnu".to_owned());
    println!("cargo:rustc-env=DISVOICE_COMMIT={commit}");
    println!("cargo:rustc-env=DISVOICE_BUILT_AT={}", built_at());
    watch_head();
    Ok(())
}

/// Compile `windows/disvoice.rc` (icône) et la lie à l'exe. Requise comme le
/// manifeste de GPUI : sans compilateur de ressources, la construction
/// échoue au lieu de produire un exe sans icône.
fn embed_windows_resources() -> Result<(), embed_resource::CompilationResult> {
    println!("cargo:rerun-if-changed=windows/disvoice.rc");
    println!("cargo:rerun-if-changed=assets/app-icon/disvoice.ico");
    embed_resource::compile("windows/disvoice.rc", embed_resource::NONE).manifest_required()
}

/// Sortie d'une commande git, sans retour à la ligne ; `None` sans git,
/// hors d'un dépôt ou en cas d'échec.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8(output.stdout).ok()?;
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}

/// Relance le script quand `HEAD` bouge : `HEAD` lui-même (changement de
/// branche, ou commit en `HEAD` détaché) et `logs/HEAD`, le journal des
/// mouvements de `HEAD`, allongé à chaque commit, même sur une branche.
/// git donne les chemins, worktrees compris. Seuls les fichiers présents
/// sont surveillés : cargo tient un fichier absent pour toujours modifié,
/// ce qui relancerait le script, et la date, à chaque construction.
fn watch_head() {
    for reference in ["HEAD", "logs/HEAD"] {
        if let Some(path) = git(&["rev-parse", "--git-path", reference])
            && let Ok(path) = std::fs::canonicalize(path)
        {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }
}

/// Date et heure UTC de la construction, `AAAA-MM-JJ HH:MM UTC`.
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

/// Jour du calendrier grégorien d'un nombre de jours depuis le 1970-01-01
/// (algorithme « civil_from_days » de Howard Hinnant).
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
