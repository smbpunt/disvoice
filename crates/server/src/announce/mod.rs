//! Adresse audio annoncée aux clients dans le candidat ICE du serveur.
//!
//! Une IP configurée est annoncée telle quelle. Un nom d'hôte (DNS
//! dynamique d'une box, par exemple) est résolu au démarrage puis à
//! intervalle régulier : le serveur suit les changements d'IP sans
//! redémarrer, et garde la dernière adresse connue quand le DNS ne répond
//! pas. Le choix parmi les adresses résolues est une fonction pure
//! (`choose`), la résolution passe par le trait [`Resolve`].

mod choose;
mod refresh;
mod resolver;

use std::net::SocketAddr;

use tokio::sync::watch;

use crate::config::{PublicAudioAddress, PublicHost};

pub(crate) use resolver::{Resolve, SystemResolver};

/// Adresse annoncée courante ; `None` tant qu'aucune n'est connue, le
/// candidat retombe alors sur l'adresse d'écoute.
pub(crate) type Announced = watch::Receiver<Option<SocketAddr>>;

/// Adresse annoncée qui ne change jamais.
pub(crate) fn fixed(address: Option<SocketAddr>) -> Announced {
    watch::channel(address).1
}

/// Adresse annoncée pour l'adresse publique configurée, le port UDP
/// écoutant sur `local`. Un nom d'hôte est résolu une première fois avant
/// de rendre la main, puis rafraîchi par une tâche de fond qui s'arrête
/// quand plus personne ne lit l'adresse.
pub(crate) async fn start<R: Resolve>(
    public: Option<&PublicAudioAddress>,
    local: SocketAddr,
    resolver: R,
) -> Announced {
    let Some(public) = public else {
        return fixed(None);
    };
    let port = public.port_or(local.port());
    match public.host() {
        PublicHost::Ip(ip) => {
            let address = SocketAddr::new(*ip, port);
            tracing::info!("adresse audio annoncée {address}");
            fixed(Some(address))
        }
        PublicHost::Name(name) => {
            let target = refresh::Target {
                name: name.clone(),
                port,
                bind: local.ip(),
            };
            refresh::spawn(target, resolver, refresh::Schedule::default()).await
        }
    }
}
