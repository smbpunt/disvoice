//! Starting model of the engine, drawn from the files read and the
//! launch configuration.

use super::{AppConfig, LaunchError, ShareBackend};
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::model::AppModel;
use crate::media::ShareSupport;
use crate::server_list::ServerList;

/// Starting model: saved servers, screen share, interface and
/// about.
pub(super) async fn initial_model(
    config: &AppConfig,
    saved: ServerList,
    interface: InterfacePrefs,
) -> Result<AppModel, LaunchError> {
    let mut model = AppModel::new(saved, config.zone);
    if let Some(backend) = config.share.clone() {
        model.set_share_support(share_support(backend).await?, true);
    }
    model.set_interface(interface, &config.locale, config.appearance);
    model.set_about(config.about.clone(), config.data_dir.clone());
    Ok(model)
}

/// F129: sharing depends on the system, read outside the Tokio tasks. Watching
/// depends on a decoder, checked afterwards without delaying the window.
async fn share_support(backend: ShareBackend) -> Result<ShareSupport, LaunchError> {
    tokio::task::spawn_blocking(move || backend.picker.support())
        .await
        .map_err(|_| LaunchError::Interrupted)
}
