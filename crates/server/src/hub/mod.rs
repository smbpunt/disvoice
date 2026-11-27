//! Registre des sessions connectées : une tâche unique possède la liste des
//! utilisateurs en ligne et diffuse les événements. Les sessions lui parlent
//! par messages, sans état partagé.

mod roster;

use disvoice_protocol::{DisconnectReason, OnlineUser, Role, ServerMessage, UserId};
use tokio::sync::{mpsc, oneshot};

use roster::Roster;
pub(crate) use roster::{Outbox, ServerFull};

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
        user: OnlineUser,
        outbox: Outbox,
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
    Broadcast(ServerMessage),
    SendTo {
        user_id: UserId,
        message: ServerMessage,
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
    /// Inscrit une session authentifiée. Une session plus ancienne de la même
    /// identité est remplacée.
    pub(crate) async fn join(
        &self,
        user: OnlineUser,
        outbox: Outbox,
    ) -> Result<Result<Ticket, ServerFull>, HubClosed> {
        let (reply, response) = oneshot::channel();
        self.send(Command::Join {
            user,
            outbox,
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

    /// Diffuse un événement à toutes les sessions.
    pub(crate) async fn broadcast(&self, message: ServerMessage) -> Result<(), HubClosed> {
        self.send(Command::Broadcast(message)).await
    }

    /// Envoie un message à la seule session de cet utilisateur.
    pub(crate) async fn send_to(
        &self,
        user_id: UserId,
        message: ServerMessage,
    ) -> Result<(), HubClosed> {
        self.send(Command::SendTo { user_id, message }).await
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

/// Démarre la tâche du registre.
pub(crate) fn spawn(max_users: usize) -> HubHandle {
    let (commands, receiver) = mpsc::channel(COMMAND_CAPACITY);
    tokio::spawn(run(receiver, Roster::new(max_users)));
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
            user,
            outbox,
            reply,
        } => handle_join(roster, user, outbox, reply),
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
        Command::Broadcast(message) => roster.broadcast(None, &message),
        Command::SendTo { user_id, message } => roster.send_to(user_id, message),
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
    user: OnlineUser,
    outbox: Outbox,
    reply: oneshot::Sender<Result<Ticket, ServerFull>>,
) {
    let user_id = user.user_id;
    let joined = match roster.join(user.clone(), outbox) {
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
mod tests {
    use super::*;
    use disvoice_protocol::Nickname;

    fn user(id: u64) -> OnlineUser {
        OnlineUser {
            user_id: UserId::new(id).unwrap(),
            nickname: Nickname::new(format!("user{id}")).unwrap(),
            role: Role::Member,
        }
    }

    #[tokio::test]
    async fn join_broadcasts_and_respects_max_users() {
        let hub = spawn(2);
        let (first_tx, mut first_rx) = mpsc::channel(8);
        let ticket = hub.join(user(1), first_tx).await.unwrap().unwrap();
        assert_eq!(ticket.users, vec![user(1)]);
        let (second_tx, _second_rx) = mpsc::channel(8);
        let ticket = hub.join(user(2), second_tx).await.unwrap().unwrap();
        assert_eq!(ticket.users.len(), 2);
        assert_eq!(
            first_rx.recv().await,
            Some(ServerMessage::UserConnected { user: user(2) })
        );
        let (third_tx, _third_rx) = mpsc::channel(8);
        assert!(matches!(
            hub.join(user(3), third_tx).await,
            Ok(Err(ServerFull))
        ));
    }

    #[tokio::test]
    async fn new_session_replaces_old_one() {
        let hub = spawn(1);
        let (old_tx, mut old_rx) = mpsc::channel(8);
        let old = hub.join(user(1), old_tx).await.unwrap().unwrap();
        let (new_tx, mut new_rx) = mpsc::channel(8);
        let new = hub.join(user(1), new_tx).await.unwrap().unwrap();
        let reason = DisconnectReason::SessionReplaced;
        assert_eq!(
            old_rx.recv().await,
            Some(ServerMessage::Disconnected { reason })
        );
        // Le départ tardif de l'ancienne session ne retire pas la nouvelle.
        hub.leave(user(1).user_id, old.serial).await.unwrap();
        hub.set_role(user(1).user_id, Role::Admin).await.unwrap();
        let expected = ServerMessage::RoleChanged {
            user_id: user(1).user_id,
            role: Role::Admin,
        };
        assert_eq!(new_rx.recv().await, Some(expected));
        assert_ne!(old.serial, new.serial);
    }

    #[tokio::test]
    async fn shutdown_disconnects_everyone() {
        let hub = spawn(5);
        let (tx, mut rx) = mpsc::channel(8);
        hub.join(user(1), tx).await.unwrap().unwrap();
        hub.shutdown().await.unwrap();
        let reason = DisconnectReason::ServerShutdown;
        assert_eq!(
            rx.recv().await,
            Some(ServerMessage::Disconnected { reason })
        );
        assert_eq!(rx.recv().await, None);
    }
}
