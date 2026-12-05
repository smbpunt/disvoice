//! Rafraîchissement périodique de l'adresse annoncée pour un nom d'hôte.

use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use tokio::sync::watch;

use super::choose::{choose, is_local_only};
use super::{Announced, Resolve};
use crate::config::HostName;

/// Intervalle entre deux résolutions quand une adresse est connue. Le
/// résolveur du système ne donne pas le TTL ; une minute suit un DNS
/// dynamique (TTL usuels de 60 à 300 s) sans charger le résolveur.
const REFRESH: Duration = Duration::from_secs(60);
/// Intervalle entre deux essais tant qu'aucune adresse n'est connue (DNS
/// pas encore prêt au démarrage du NAS, par exemple).
const RETRY: Duration = Duration::from_secs(10);

/// Nom à résoudre, port annoncé et adresse d'écoute du socket UDP.
pub(super) struct Target {
    pub(super) name: HostName,
    pub(super) port: u16,
    pub(super) bind: IpAddr,
}

/// Cadence des résolutions.
#[derive(Debug, Clone, Copy)]
pub(super) struct Schedule {
    refresh: Duration,
    retry: Duration,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            refresh: REFRESH,
            retry: RETRY,
        }
    }
}

/// Résolution qui n'a rien donné d'annonçable.
#[derive(Debug, thiserror::Error)]
enum ResolveError {
    /// Le résolveur a échoué (nom inconnu, DNS muet, délai dépassé).
    #[error("{0}")]
    Lookup(io::Error),
    /// Des adresses, mais aucune que le socket puisse servir.
    #[error("aucune adresse utilisable parmi {0:?}")]
    Unusable(Vec<SocketAddr>),
}

/// Résout `target` une première fois, puis lance la tâche qui la
/// rafraîchit ; elle s'arrête quand toutes les copies de l'adresse rendue
/// ont disparu.
pub(super) async fn spawn<R: Resolve>(
    target: Target,
    resolver: R,
    schedule: Schedule,
) -> Announced {
    let (sender, mut receiver) = watch::channel(None);
    let mut refresher = Refresher {
        target,
        resolver,
        sender,
        failing: false,
    };
    refresher.refresh().await;
    // La première résolution fait partie de l'état rendu, pas d'un changement.
    receiver.mark_unchanged();
    tokio::spawn(refresher.run(schedule));
    receiver
}

/// État de la tâche de rafraîchissement.
struct Refresher<R> {
    target: Target,
    resolver: R,
    sender: watch::Sender<Option<SocketAddr>>,
    /// La dernière résolution a échoué : l'échec est déjà signalé.
    failing: bool,
}

impl<R: Resolve> Refresher<R> {
    async fn run(mut self, schedule: Schedule) {
        loop {
            let wait = match *self.sender.borrow() {
                Some(_) => schedule.refresh,
                None => schedule.retry,
            };
            tokio::select! {
                () = self.sender.closed() => return,
                () = tokio::time::sleep(wait) => {}
            }
            self.refresh().await;
        }
    }

    async fn refresh(&mut self) {
        match self.resolve().await {
            Ok(address) => self.found(address),
            Err(error) => self.failed(&error),
        }
    }

    async fn resolve(&self) -> Result<SocketAddr, ResolveError> {
        let found = self
            .resolver
            .lookup(self.target.name.as_str(), self.target.port)
            .await
            .map_err(ResolveError::Lookup)?;
        choose(&found, self.target.bind).ok_or(ResolveError::Unusable(found))
    }

    /// Publie `address` si elle change ; ne journalise que les changements.
    fn found(&mut self, address: SocketAddr) {
        self.failing = false;
        let changed = self.sender.send_if_modified(|current| {
            let changed = *current != Some(address);
            *current = Some(address);
            changed
        });
        if !changed {
            return;
        }
        let name = &self.target.name;
        tracing::info!("adresse audio annoncée {address}, résolue depuis {name}");
        if is_local_only(address.ip()) {
            tracing::warn!(
                "{address} (résolue depuis {name}) n'est joignable que sur le réseau local : \
                 les clients extérieurs n'auront pas l'audio ; vérifier que le nom pointe \
                 vers l'IP publique"
            );
        }
    }

    /// Garde la dernière adresse connue ; ne signale que le premier échec
    /// d'une série.
    fn failed(&mut self, error: &ResolveError) {
        if std::mem::replace(&mut self.failing, true) {
            return;
        }
        let name = &self.target.name;
        match *self.sender.borrow() {
            Some(last) => {
                tracing::warn!("résolution de {name} impossible ({error}) : {last} reste annoncée")
            }
            None => tracing::warn!(
                "résolution de {name} impossible ({error}) : l'adresse d'écoute est annoncée \
                 en attendant, nouvel essai toutes les {} s",
                RETRY.as_secs()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};

    use super::*;

    /// Résolveur qui rend des réponses écrites d'avance, puis des échecs.
    #[derive(Clone, Default)]
    struct Scripted {
        answers: Arc<Mutex<VecDeque<io::Result<Vec<SocketAddr>>>>>,
        calls: Arc<AtomicUsize>,
    }

    impl Scripted {
        fn new(answers: Vec<io::Result<&str>>) -> Self {
            let answers = answers
                .into_iter()
                .map(|answer| answer.map(|text| vec![text.parse().unwrap()]))
                .collect();
            Self {
                answers: Arc::new(Mutex::new(answers)),
                calls: Arc::default(),
            }
        }
    }

    impl Resolve for Scripted {
        async fn lookup(&self, _name: &str, _port: u16) -> io::Result<Vec<SocketAddr>> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let next = self.answers.lock().unwrap().pop_front();
            next.unwrap_or_else(|| Err(dns_down()))
        }
    }

    fn dns_down() -> io::Error {
        io::Error::new(io::ErrorKind::TimedOut, "DNS muet")
    }

    fn target() -> Target {
        Target {
            name: "ts.exemple.org".parse().unwrap(),
            port: 7444,
            bind: "0.0.0.0".parse().unwrap(),
        }
    }

    fn address(text: &str) -> Option<SocketAddr> {
        Some(text.parse().unwrap())
    }

    #[tokio::test(start_paused = true)]
    async fn follows_ip_changes() {
        let resolver = Scripted::new(vec![Ok("203.0.113.7:7444"), Ok("198.51.100.9:7444")]);
        let mut announced = spawn(target(), resolver, Schedule::default()).await;
        assert_eq!(*announced.borrow(), address("203.0.113.7:7444"));
        let before = tokio::time::Instant::now();
        announced.changed().await.unwrap();
        assert_eq!(*announced.borrow(), address("198.51.100.9:7444"));
        assert_eq!(before.elapsed(), REFRESH);
    }

    #[tokio::test(start_paused = true)]
    async fn keeps_the_last_address_while_dns_fails() {
        let resolver = Scripted::new(vec![
            Ok("203.0.113.7:7444"),
            Err(dns_down()),
            Err(dns_down()),
            Ok("198.51.100.9:7444"),
        ]);
        let mut announced = spawn(target(), resolver, Schedule::default()).await;
        // Les échecs ne publient rien : le prochain changement est la
        // nouvelle adresse, trois rafraîchissements plus tard.
        let before = tokio::time::Instant::now();
        announced.changed().await.unwrap();
        assert_eq!(*announced.borrow(), address("198.51.100.9:7444"));
        assert_eq!(before.elapsed(), REFRESH * 3);
    }

    #[tokio::test(start_paused = true)]
    async fn starts_without_address_and_retries_quickly() {
        let resolver = Scripted::new(vec![Err(dns_down()), Ok("203.0.113.7:7444")]);
        let mut announced = spawn(target(), resolver, Schedule::default()).await;
        assert_eq!(*announced.borrow(), None);
        let before = tokio::time::Instant::now();
        announced.changed().await.unwrap();
        assert_eq!(*announced.borrow(), address("203.0.113.7:7444"));
        assert_eq!(before.elapsed(), RETRY);
    }

    #[tokio::test(start_paused = true)]
    async fn unusable_answers_are_not_announced() {
        let resolver = Scripted::new(vec![Ok("[2001:db8::1]:7444")]);
        let announced = spawn(target(), resolver, Schedule::default()).await;
        assert_eq!(*announced.borrow(), None);
    }

    #[tokio::test(start_paused = true)]
    async fn stops_when_nobody_reads_the_address() {
        let resolver = Scripted::new(vec![Ok("203.0.113.7:7444")]);
        let calls = Arc::clone(&resolver.calls);
        let announced = spawn(target(), resolver, Schedule::default()).await;
        drop(announced);
        tokio::time::sleep(REFRESH * 10).await;
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
