//! Modèle de départ du moteur, tiré des fichiers lus et de la
//! configuration du lancement.

use super::{AppConfig, LaunchError, ShareBackend};
use crate::app::interface_prefs::InterfacePrefs;
use crate::app::model::AppModel;
use crate::media::ShareSupport;
use crate::server_list::ServerList;

/// Modèle de départ : serveurs enregistrés, partage d'écran, interface et
/// à-propos.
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

/// F129 : partager dépend du système, lu hors des tâches Tokio. Regarder
/// dépend d'un décodeur, vérifié ensuite sans retarder la fenêtre.
async fn share_support(backend: ShareBackend) -> Result<ShareSupport, LaunchError> {
    tokio::task::spawn_blocking(move || backend.picker.support())
        .await
        .map_err(|_| LaunchError::Interrupted)
}
