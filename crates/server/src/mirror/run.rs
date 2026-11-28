//! Boucle du miroir : scrute le fichier à intervalle régulier, applique
//! ses changements à chaud (F81), et le réécrit quand un client change la
//! configuration (F80).

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use super::boot::Booted;
use super::sync::{BaseDecision, FileChange, FileDecision, Mirror};
use super::watch::{Event, Watcher};
use super::write::{blocking, write_atomic};
use super::{MirrorPaths, apply_file, rewrite_from_base};
use crate::net::Context;

/// Boucle du miroir en cours.
pub(crate) struct MirrorTask {
    stop: oneshot::Sender<()>,
    task: JoinHandle<()>,
}

impl MirrorTask {
    /// Arrête la boucle, après avoir réécrit un changement en attente.
    pub(crate) async fn stop(self) {
        // La boucle a pu s'arrêter d'elle-même.
        let _ = self.stop.send(());
        if let Err(error) = self.task.await {
            tracing::warn!("arrêt du miroir : {error}");
        }
    }
}

/// État de la boucle.
struct Runner {
    context: Arc<Context>,
    paths: MirrorPaths,
    mirror: Mirror,
    /// Rendu par chaque scrutation ; absent si le runtime s'arrête.
    watcher: Option<Watcher>,
    /// Dernière erreur de lecture signalée, pour ne pas la répéter.
    last_io_error: Option<String>,
}

/// Lance la boucle : scrutation toutes les `period`, signaux des sessions.
pub(crate) fn spawn(
    context: Arc<Context>,
    paths: MirrorPaths,
    booted: Booted,
    signals: mpsc::Receiver<()>,
    period: Duration,
) -> MirrorTask {
    let runner = Runner {
        context,
        paths,
        mirror: booted.mirror,
        watcher: Some(booted.watcher),
        last_io_error: None,
    };
    let (stop, stopped) = oneshot::channel();
    let task = tokio::spawn(runner.run(signals, stopped, period));
    MirrorTask { stop, task }
}

impl Runner {
    async fn run(
        mut self,
        mut signals: mpsc::Receiver<()>,
        mut stopped: oneshot::Receiver<()>,
        period: Duration,
    ) {
        let mut ticks = tokio::time::interval(period);
        ticks.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                _ = &mut stopped => {
                    if signals.try_recv().is_ok() {
                        self.on_base_change().await;
                    }
                    break;
                }
                Some(()) = signals.recv() => self.on_base_change().await,
                _ = ticks.tick() => {
                    if !self.on_tick().await {
                        break;
                    }
                }
            }
        }
    }

    /// Une scrutation ; faux si la boucle doit s'arrêter.
    async fn on_tick(&mut self) -> bool {
        let Some(watcher) = self.watcher.take() else {
            return false;
        };
        let (watcher, event) = match watcher.poll().await {
            Ok(polled) => polled,
            Err(error) => {
                tracing::error!("surveillance de la configuration arrêtée : {error}");
                return false;
            }
        };
        self.watcher = Some(watcher);
        match event {
            Ok(event) => {
                self.last_io_error = None;
                self.on_event(event).await;
            }
            Err(error) => self.report_io(&error),
        }
        true
    }

    fn report_io(&mut self, error: &std::io::Error) {
        let text = error.to_string();
        if self.last_io_error.as_ref() != Some(&text) {
            tracing::warn!("lecture de {} : {text}", self.paths.file.display());
            self.last_io_error = Some(text);
        }
    }

    async fn on_event(&mut self, event: Event) {
        match event {
            Event::Quiet => {}
            Event::Changed(text) => self.on_file(&text).await,
            Event::Missing => self.on_missing().await,
        }
    }

    async fn on_file(&mut self, text: &str) {
        match self.mirror.on_file(text) {
            FileDecision::Ignore => {}
            FileDecision::Reject(error) => {
                tracing::error!(
                    "{} invalide, ignoré (le fichier n'est pas modifié) : {error}",
                    self.paths.file.display()
                );
                self.mirror.reject();
            }
            FileDecision::Apply(change) => self.apply(change).await,
        }
    }

    /// Applique les changements du fichier, annonce leurs effets aux
    /// sessions, puis réécrit le fichier depuis l'état.
    async fn apply(&mut self, change: FileChange) {
        let path = self.paths.file.display().to_string();
        if change.network_changed {
            tracing::warn!(
                "section [network] modifiée dans {path} : prise en compte au prochain \
                 redémarrage seulement"
            );
        }
        let has_changes = !change.changes.is_empty();
        let now = self.context.clock.now();
        let revisions = self.context.layout_revisions.clone();
        let database = self.context.database.clone();
        match apply_file(&database, &self.paths, change, None, now, &revisions).await {
            Ok(applied) => {
                if has_changes {
                    tracing::info!(
                        "configuration appliquée depuis {path} :\n{}",
                        applied.outcome.summary
                    );
                }
                self.written(applied.written.as_deref());
                self.mirror.settle(applied.synced);
                let effects = applied.outcome.effects;
                if let Err(error) =
                    crate::provisioning::publish(&self.context, effects, applied.revision).await
                {
                    tracing::warn!("annonce de la configuration du fichier : {error:?}");
                }
            }
            Err(error) => {
                tracing::error!("{path} non appliqué (le fichier n'est pas modifié) : {error}");
                self.mirror.reject();
            }
        }
    }

    /// Un client a changé la configuration : réécrire le fichier.
    async fn on_base_change(&mut self) {
        match self.mirror.on_base_change() {
            BaseDecision::Wait => tracing::info!(
                "{} invalide : changement de configuration réécrit une fois le fichier corrigé",
                self.paths.file.display()
            ),
            BaseDecision::Rewrite => {
                let database = self.context.database.clone();
                let synced = self.mirror.synced().clone();
                match rewrite_from_base(&database, &self.paths, &synced).await {
                    Ok(Some(rewritten)) => {
                        self.written(Some(&rewritten.text));
                        self.mirror.settle(rewritten);
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::error!("réécriture de {} : {error}", self.paths.file.display())
                    }
                }
            }
        }
    }

    /// Fichier supprimé : remis tel que synchronisé, puis à jour de l'état.
    async fn on_missing(&mut self) {
        let synced = self.mirror.synced().clone();
        tracing::warn!(
            "{} supprimé : réécrit depuis l'état du serveur",
            self.paths.file.display()
        );
        let (path, text) = (self.paths.file.clone(), synced.text.clone());
        if let Err(error) = blocking(move || write_atomic(&path, &text)).await {
            tracing::error!("réécriture de {} : {error}", self.paths.file.display());
            return;
        }
        self.written(Some(&synced.text));
        self.mirror.settle(synced);
        self.on_base_change().await;
    }

    /// Le serveur a écrit `text` : la surveillance ne le relira pas.
    fn written(&mut self, text: Option<&str>) {
        if let (Some(watcher), Some(text)) = (self.watcher.as_mut(), text) {
            watcher.accept_own(text);
        }
    }
}
