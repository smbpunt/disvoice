//! Liens sous macOS : le schéma est déclaré par `Info.plist`
//! (`CFBundleURLTypes`) et inscrit par LaunchServices à l'installation de
//! l'application ; le système garde une seule instance de l'application et
//! lui remet les liens (GPUI : `on_open_urls`). Rien à faire au lancement.

use std::path::Path;

use super::{Instance, Received, UrlError};

pub(super) fn register_scheme() -> Result<(), UrlError> {
    Ok(())
}

pub(super) fn claim_instance(
    _link: Option<&str>,
    _data_dir: &Path,
    _deliver: impl Fn(Received) + Send + 'static,
) -> Result<Instance, UrlError> {
    Ok(Instance::Primary)
}
