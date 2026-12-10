//! Links on macOS: the scheme is declared by `Info.plist`
//! (`CFBundleURLTypes`) and registered by LaunchServices when the
//! application is installed; the system keeps a single instance of the application and
//! hands it the links (GPUI: `on_open_urls`). Nothing to do at launch.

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
