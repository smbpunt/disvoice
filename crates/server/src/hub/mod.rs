//! Registre des sessions connectées : une tâche unique possède la liste des
//! utilisateurs en ligne, ce que chacun a le droit de voir et la politique
//! des canaux, et diffuse les événements en les filtrant par destinataire.
//! Les sessions lui parlent par messages, sans état partagé.

mod chat;
mod roster;
mod scope;

use disvoice_protocol::{
    ChannelId, ChatMessage, DisconnectReason, OnlineUser, Role, ServerMessage, UserId,
};
use tokio::sync::{mpsc, oneshot};

use crate::config::MaxUsers;
use crate::server_info::Layout;
pub(crate) use chat::ChatEvent;
use roster::GuestChange;
use roster::Roster;
pub(crate) use roster::{OnlineSession, Outbox, ServerFull};
pub(crate) use scope::{LayoutRevision, LayoutRevisions, Scope};

/// Capacité de la file d'envoi de chaque session.
pub(crate) const OUTBOX_CAPACITY: usize = 256;

/// Capacité de la file de commandes du registre.
const COMMAND_CAPACITY: usize = 1024;

/// Session inscrite au registre.
#[derive(Debug)]
pub(crate) struct Ticket {
    /// Numéro de la session, pour se désinscrire sans toucher une session
    /// plus récente de la même identité.
    pub(crate) serial: u64,
    /// Utilisateurs en ligne, soi compris.
    pub(crate) users: Vec<OnlineUser>,
}

enum Command {
    Join {
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
        reply: oneshot::Sender<Result<Ticket, ServerFull>>,
    },
    Leave {
        user_id: UserId,
        serial: u64,
    },
    SetRole {
        user_id: UserId,
        role: Role,
    },
    SetGuest {
        user_id: UserId,
        change: GuestChange,
    },
    SessionOf {
        user_id: UserId,
        reply: oneshot::Sender<Option<OnlineSession>>,
    },
    Broadcast {
        scope: Scope,
        message: ServerMessage,
    },
    BroadcastChat {
        event: ChatEvent,
        message: ChatMessage,
    },
    Layout(Layout, LayoutRevision),
    SendTo {
        user_id: UserId,
        message: ServerMessage,
    },
    Sessions {
        reply: oneshot::Sender<Vec<OnlineSession>>,
    },
    Disconnect {
        user_id: UserId,
        reason: DisconnectReason,
        reply: oneshot::Sender<bool>,
    },
    Shutdown,
}

/// Le registre s'est arrêté.
#[derive(Debug, Clone, Copy, thiserror::Error)]
#[error("registre des sessions arrêté")]
pub(crate) struct HubClosed;

/// Accès au registre, clonable entre les sessions.
#[derive(Clone)]
pub(crate) struct HubHandle {
    commands: mpsc::Sender<Command>,
}

impl HubHandle {
    /// Inscrit une session authentifiée si le serveur compte moins de
    /// `max_users` sessions, limite lue en base à chaque connexion. Une
    /// session plus ancienne de la même identité est remplacée.
    pub(crate) async fn join(
        &self,
        session: OnlineSession,
        outbox: Outbox,
        max_users: MaxUsers,
    ) -> Result<Result<Ticket, ServerFull>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Join {
            session,
            outbox,
            max_users,
            reply,
        })
        .await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Désinscrit une session.
    pub(crate) async fn leave(&self, user_id: UserId, serial: u64) -> Result<(), HubClosed> {
        self.send(Command::Leave { user_id, serial }).await
    }

    /// Change le rôle d'un utilisateur en ligne et le diffuse à tous.
    pub(crate) async fn set_role(&self, user_id: UserId, role: Role) -> Result<(), HubClosed> {
        self.send(Command::SetRole { user_id, role }).await
    }

    /// Invite `user_id` dans ce canal réservé (F110) : il en voit le vocal
    /// jusqu'à `leave_guest`.
    pub(crate) async fn enter_guest(
        &self,
        user_id: UserId,
        channel: ChannelId,
    ) -> Result<(), HubClosed> {
        let command = Command::SetGuest {
            user_id,
            change: GuestChange::Enter(channel),
        };
        self.send(command).await
    }

    /// Fin de l'invitation de `user_id` dans `channel`, s'il y est encore
    /// invité : il reçoit la disposition sans ce canal.
    pub(crate) async fn leave_guest(
        &self,
        user_id: UserId,
        channel: ChannelId,
    ) -> Result<(), HubClosed> {
        let command = Command::SetGuest {
            user_id,
            change: GuestChange::Leave(channel),
        };
        self.send(command).await
    }

    /// Session en ligne de cet utilisateur, avec son rôle et son invitation
    /// à jour.
    pub(crate) async fn session_of(
        &self,
        user_id: UserId,
    ) -> Result<Option<OnlineSession>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::SessionOf { user_id, reply }).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Diffuse un événement aux sessions admises par `scope`.
    pub(crate) async fn broadcast(
        &self,
        scope: Scope,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::Broadcast { scope, message }).await
    }

    /// Diffuse un message de chat créé ou modifié à ceux qui peuvent le
    /// lire, chacun avec la variante du message cité choisie pour lui
    /// (F213). `message` est tel que stocké.
    pub(crate) async fn broadcast_chat(
        &self,
        event: ChatEvent,
        message: ChatMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::BroadcastChat { event, message }).await
    }

    /// Nouvelle disposition : chaque session reçoit `layout_changed` avec
    /// les canaux qu'elle voit, et les diffusions suivantes suivent la
    /// nouvelle politique des canaux. Ignorée si une disposition plus
    /// récente est déjà arrivée.
    pub(crate) async fn publish_layout(
        &self,
        layout: Layout,
        revision: LayoutRevision,
    ) -> Result<(), HubClosed> {
        self.send(Command::Layout(layout, revision)).await
    }

    /// Envoie un message à la seule session de cet utilisateur.
    pub(crate) async fn send_to(
        &self,
        user_id: UserId,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::SendTo { user_id, message }).await
    }

    /// Sessions en ligne, avec ce que chacune voit.
    pub(crate) async fn sessions(&self) -> Result<Vec<OnlineSession>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Sessions { reply }).await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Déconnecte un utilisateur avec cette raison ; `false` s'il était
    /// hors ligne.
    pub(crate) async fn disconnect(
        &self,
        user_id: UserId,
        reason: DisconnectReason,
    ) -> Result<bool, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Disconnect {
            user_id,
            reason,
            reply,
        })
        .await?;
        response.await.map_err(|_| HubClosed)
    }

    /// Prévient toutes les sessions de l'arrêt du serveur et les ferme.
    pub(crate) async fn shutdown(&self) -> Result<(), HubClosed> {
        self.send(Command::Shutdown).await
    }

    async fn send(&self, command: Command) -> Result<(), HubClosed> {
        self.commands.send(command).await.map_err(|_| HubClosed)
    }
}

/// Démarre la tâche du registre avec la disposition courante des canaux.
pub(crate) fn spawn(layout: &Layout) -> HubHandle {
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    tokio::spawn(run(receiver, Roster::new(layout)));
    HubHandle { commands }
}

async fn run(mut commands: mpsc::Receiver<Command>, mut roster: Roster) {
    while let Some(command) = commands.recv().await {
        handle(&mut roster, command);
    }
}

fn handle(roster: &mut Roster, command: Command) {
    match command {
        Command::Join {
            session,
            outbox,
            max_users,
            reply,
        } => handle_join(roster, session, outbox, max_users, reply),
        Command::Leave { user_id, serial } => {
            if roster.leave(user_id, serial) {
                let message = ServerMessage::UserDisconnected { user_id };
                roster.broadcast(Some(user_id), &message);
            }
        }
        Command::SetRole { user_id, role } => {
            if roster.set_role(user_id, role) {
                roster.broadcast(None, &ServerMessage::RoleChanged { user_id, role });
            }
        }
        Command::SetGuest { user_id, change } => roster.set_guest(user_id, change),
        Command::SessionOf { user_id, reply } => {
            // Le demandeur a pu abandonner.
            let _ = reply.send(roster.session_of(user_id));
        }
        Command::Broadcast { scope, message } => roster.broadcast_to(scope, &message),
        Command::BroadcastChat { event, message } => roster.broadcast_chat(event, &message),
        Command::Layout(layout, revision) => roster.publish_layout(&layout, revision),
        Command::SendTo { user_id, message } => roster.send_to(user_id, message),
        Command::Sessions { reply } => {
            // Le demandeur a pu abandonner.
            let _ = reply.send(roster.sessions());
        }
        Command::Disconnect {
            user_id,
            reason,
            reply,
        } => {
            // Le demandeur a pu abandonner : la déconnexion a lieu quand même.
            let _ = reply.send(roster.disconnect(user_id, reason));
        }
        Command::Shutdown => {
            let reason = DisconnectReason::ServerShutdown;
            roster.broadcast(None, &ServerMessage::Disconnected { reason });
            roster.clear();
        }
    }
}

fn handle_join(
    roster: &mut Roster,
    session: OnlineSession,
    outbox: Outbox,
    max_users: MaxUsers,
    reply: oneshot::Sender<Result<Ticket, ServerFull>>,
) {
    let user = session.user.clone();
    let user_id = user.user_id;
    let joined = match roster.join(session, outbox, max_users) {
        Ok(joined) => joined,
        Err(full) => {
            // Le demandeur a pu abandonner : rien à annuler.
            let _ = reply.send(Err(full));
            return;
        }
    };
    if let Some(previous) = joined.replaced {
        let reason = DisconnectReason::SessionReplaced;
        // L'ancienne session peut déjà être fermée.
        let _ = previous.try_send(ServerMessage::Disconnected { reason });
    }
    roster.broadcast(Some(user_id), &ServerMessage::UserConnected { user });
    let ticket = Ticket {
        serial: joined.serial,
        users: roster.users(),
    };
    if reply.send(Ok(ticket)).is_err() && roster.leave(user_id, joined.serial) {
        // Le demandeur a disparu : il ne se désinscrira jamais lui-même.
        roster.broadcast(Some(user_id), &ServerMessage::UserDisconnected { user_id });
    }
}

#[cfg(test)]
mod tests;
