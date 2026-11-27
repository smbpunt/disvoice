//! Un client simulé du test de charge : se connecte, rejoint son canal
//! vocal, émet des trames factices s'il est locuteur et compte ce qu'il
//! reçoit, au rythme des phases données par l'orchestrateur.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, bail};
use disvoice_client_core::{
    ConnectRequest, Connection, Identity, KnownServers, OutgoingFrame, VoiceSession, connect,
};
use disvoice_protocol::{Bitrate, ChannelId, Nickname, ServerMessage, UserId};
use tokio::sync::{Semaphore, mpsc, watch};

use super::stats::{Counts, ListenerStats, WARMUP_FLAG};
use crate::synthetic::{self, Header};

/// Phase du test, publiée par l'orchestrateur.
#[derive(Debug, Clone)]
pub(super) enum Phase {
    /// Connexion et entrée dans les canaux.
    Joining,
    /// Les locuteurs émettent des trames d'amorçage ; chacun attend
    /// d'entendre tous ceux de son canal (locuteurs par canal).
    WarmUp(Arc<Speakers>),
    /// Mesure : chaque locuteur émet exactement le nombre prévu de trames.
    Measure,
    /// Fin : chacun rend ses comptes.
    Done,
}

/// Locuteurs de chaque canal.
pub(super) type Speakers = HashMap<ChannelId, Vec<UserId>>;

/// Rôle d'un client dans son canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    /// Émet des trames et écoute.
    Speaker,
    /// Écoute seulement.
    Listener,
}

impl Part {
    /// Nom affiché dans le rapport.
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Speaker => "locuteur",
            Self::Listener => "auditeur",
        }
    }
}

/// Avancement d'un client, pour l'orchestrateur.
#[derive(Debug)]
pub(super) enum Progress {
    /// Entré dans son canal vocal.
    Joined { index: usize, user: UserId },
    /// Entend tous les locuteurs de son canal.
    Ready { index: usize },
}

/// Rôle d'un client.
#[derive(Debug, Clone, Copy)]
pub(super) struct ClientPlan {
    pub(super) index: usize,
    pub(super) channel: ChannelId,
    pub(super) bitrate: Bitrate,
    pub(super) part: Part,
}

/// Ce que partagent tous les clients simulés.
pub(super) struct ClientShared {
    pub(super) request: ConnectRequest,
    /// Suffixe des pseudos, propre à ce lancement (pseudos uniques, F04).
    pub(super) tag: String,
    pub(super) known: KnownServers,
    /// Authentifications simultanées : le serveur en refuse plus de 5 par IP.
    pub(super) connect_slots: Semaphore,
    /// Trames mesurées par locuteur.
    pub(super) frames: u64,
}

/// Bilan d'un client.
#[derive(Debug)]
pub(super) struct ClientResult {
    pub(super) plan: ClientPlan,
    pub(super) user: UserId,
    pub(super) counts: Counts,
    pub(super) delays_us: Vec<u64>,
}

/// Client connecté, dans son canal.
struct Simulated {
    plan: ClientPlan,
    me: UserId,
    connection: Connection,
    session: VoiceSession,
    stats: ListenerStats,
    phase: Phase,
    /// Trames émises (numérotation RTP).
    sent: u64,
    /// Trames mesurées émises.
    measured: u64,
    frames: u64,
    ready: bool,
}

/// Fait vivre un client jusqu'à la phase `Done`.
pub(super) async fn run(
    plan: ClientPlan,
    shared: Arc<ClientShared>,
    mut phase: watch::Receiver<Phase>,
    progress: mpsc::Sender<Progress>,
) -> anyhow::Result<ClientResult> {
    let mut client = Simulated::join(plan, &shared).await?;
    progress
        .send(Progress::Joined {
            index: plan.index,
            user: client.me,
        })
        .await?;
    let mut ticker = tokio::time::interval(Duration::from_millis(20));
    loop {
        tokio::select! {
            _ = ticker.tick(), if plan.part == Part::Speaker => client.speak(),
            message = client.connection.next_message() => {
                let message = message.context("connexion interrompue")?;
                client.on_message(&message).await?;
            }
            frame = client.session.next_frame() => {
                let frame = frame.context("session vocale fermée")?;
                client.stats.record(frame.user_id, &frame.payload, synthetic::now_us());
                if client.warmed_up() {
                    progress.send(Progress::Ready { index: plan.index }).await?;
                }
            }
            changed = phase.changed() => {
                changed.context("orchestrateur arrêté")?;
                let next = phase.borrow_and_update().clone();
                if client.enter(next) {
                    progress.send(Progress::Ready { index: plan.index }).await?;
                }
                if matches!(client.phase, Phase::Done) {
                    break;
                }
            }
        }
    }
    Ok(client.finish().await)
}

impl Simulated {
    /// Connexion (en nombre limité à la fois), puis entrée dans le canal.
    async fn join(plan: ClientPlan, shared: &ClientShared) -> anyhow::Result<Self> {
        let identity = Identity::generate()?;
        let mut request = shared.request.clone();
        request.nickname = Nickname::new(format!("charge-{}-{:02}", shared.tag, plan.index))?;
        let mut known = shared.known.clone();
        let mut connection = {
            let _slot = shared.connect_slots.acquire().await?;
            connect(&request, &identity, &mut known)
                .await
                .with_context(|| format!("connexion du client {}", plan.index))?
        };
        let me = connection.welcome().user_id;
        let session = VoiceSession::join(&mut connection, plan.channel).await?;
        Ok(Self {
            plan,
            me,
            connection,
            session,
            stats: ListenerStats::new(shared.frames),
            phase: Phase::Joining,
            sent: 0,
            measured: 0,
            frames: shared.frames,
            ready: false,
        })
    }

    /// Nouvelle phase ; rend `true` si le client se déclare prêt d'emblée
    /// (aucun locuteur à attendre).
    fn enter(&mut self, phase: Phase) -> bool {
        if let Phase::WarmUp(speakers) = &phase {
            let me = self.me;
            let others = speakers
                .get(&self.plan.channel)
                .into_iter()
                .flatten()
                .copied()
                .filter(|speaker| *speaker != me);
            self.stats.expect(others);
        }
        self.phase = phase;
        self.warmed_up()
    }

    /// Vrai la première fois que le client entend tous ses locuteurs.
    fn warmed_up(&mut self) -> bool {
        if self.ready || !matches!(self.phase, Phase::WarmUp(_)) || !self.stats.is_warm() {
            return false;
        }
        self.ready = true;
        true
    }

    /// Une trame toutes les 20 ms : d'amorçage, puis mesurée.
    fn speak(&mut self) {
        let sequence = match self.phase {
            Phase::Joining | Phase::Done => return,
            Phase::WarmUp(_) => WARMUP_FLAG | self.sent,
            Phase::Measure if self.measured < self.frames => {
                self.measured += 1;
                self.measured - 1
            }
            Phase::Measure => return,
        };
        let header = Header {
            sender: self.me.get(),
            sequence,
            sent_at_us: synthetic::now_us(),
        };
        let payload = synthetic::encode(header, synthetic::frame_bytes(self.plan.bitrate));
        let frame = OutgoingFrame {
            sequence: self.sent,
            payload,
        };
        self.sent += 1;
        // File pleine : trame perdue, comptée comme telle chez les auditeurs.
        let _ = self.session.send_frame(frame);
    }

    async fn on_message(&mut self, message: &ServerMessage) -> anyhow::Result<()> {
        if let Some(reply) = self.session.handle_server_message(message).await? {
            self.connection.send(reply).await?;
        }
        if let ServerMessage::Disconnected { reason } = message {
            bail!("client {} déconnecté : {reason:?}", self.plan.index);
        }
        Ok(())
    }

    async fn finish(self) -> ClientResult {
        self.session.close().await;
        // Fin de test : une fermeture ratée ne change rien aux comptes.
        let _ = self.connection.close().await;
        let counts = self.stats.counts();
        ClientResult {
            plan: self.plan,
            user: self.me,
            counts,
            delays_us: self.stats.into_delays(),
        }
    }
}
