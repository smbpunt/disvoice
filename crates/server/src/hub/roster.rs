//! Liste des sessions en ligne : logique pure, sans tâche ni réseau.

use std::collections::HashMap;

use disvoice_protocol::{DisconnectReason, OnlineUser, Role, ServerMessage, UserId};
use tokio::sync::mpsc;

/// File d'envoi d'une session.
pub(crate) type Outbox = mpsc::Sender<ServerMessage>;

/// Nombre maximal d'utilisateurs connectés atteint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("serveur plein")]
pub(crate) struct ServerFull;

/// Résultat d'une inscription.
#[derive(Debug)]
pub(crate) struct Joined {
    /// Numéro attribué à la session.
    pub(crate) serial: u64,
    /// File de la session remplacée, pour la prévenir.
    pub(crate) replaced: Option<Outbox>,
}

#[derive(Debug)]
struct Entry {
    serial: u64,
    user: OnlineUser,
    outbox: Outbox,
}

/// Sessions en ligne, une par identité.
#[derive(Debug)]
pub(crate) struct Roster {
    max_users: usize,
    next_serial: u64,
    entries: HashMap<UserId, Entry>,
}

impl Roster {
    /// Liste vide, limitée à `max_users` sessions.
    pub(crate) fn new(max_users: usize) -> Self {
        Self {
            max_users,
            next_serial: 1,
            entries: HashMap::new(),
        }
    }

    /// Inscrit une session ; remplace celle de la même identité, sans
    /// compter dans la limite.
    pub(crate) fn join(&mut self, user: OnlineUser, outbox: Outbox) -> Result<Joined, ServerFull> {
        let already_online = self.entries.contains_key(&user.user_id);
        if !already_online && self.entries.len() >= self.max_users {
            return Err(ServerFull);
        }
        let serial = self.next_serial;
        self.next_serial += 1;
        let entry = Entry {
            serial,
            user: user.clone(),
            outbox,
        };
        let replaced = self
            .entries
            .insert(user.user_id, entry)
            .map(|old| old.outbox);
        Ok(Joined { serial, replaced })
    }

    /// Retire la session `serial` de cet utilisateur ; `false` si elle a
    /// déjà été remplacée ou retirée.
    pub(crate) fn leave(&mut self, user_id: UserId, serial: u64) -> bool {
        let current = self
            .entries
            .get(&user_id)
            .is_some_and(|entry| entry.serial == serial);
        if current {
            self.entries.remove(&user_id);
        }
        current
    }

    /// Change le rôle d'un utilisateur en ligne ; `false` s'il est hors ligne.
    pub(crate) fn set_role(&mut self, user_id: UserId, role: Role) -> bool {
        match self.entries.get_mut(&user_id) {
            Some(entry) => {
                entry.user.role = role;
                true
            }
            None => false,
        }
    }

    /// Utilisateurs en ligne, par identifiant croissant.
    pub(crate) fn users(&self) -> Vec<OnlineUser> {
        let mut users: Vec<OnlineUser> = self
            .entries
            .values()
            .map(|entry| entry.user.clone())
            .collect();
        users.sort_by_key(|user| user.user_id);
        users
    }

    /// Envoie `message` à la seule session de `user_id`. Une session dont la
    /// file est pleine ou fermée est retirée, et son départ diffusé.
    pub(crate) fn send_to(&mut self, user_id: UserId, message: ServerMessage) {
        let failed = self
            .entries
            .get(&user_id)
            .is_some_and(|entry| entry.outbox.try_send(message).is_err());
        if failed {
            self.entries.remove(&user_id);
            self.broadcast(Some(user_id), &ServerMessage::UserDisconnected { user_id });
        }
    }

    /// Prévient la session de `user_id` de sa déconnexion, la retire et
    /// diffuse son départ ; `false` si l'utilisateur est hors ligne.
    pub(crate) fn disconnect(&mut self, user_id: UserId, reason: DisconnectReason) -> bool {
        let Some(entry) = self.entries.remove(&user_id) else {
            return false;
        };
        // La session peut déjà être fermée : elle part de toute façon.
        let _ = entry
            .outbox
            .try_send(ServerMessage::Disconnected { reason });
        self.broadcast(Some(user_id), &ServerMessage::UserDisconnected { user_id });
        true
    }

    /// Retire toutes les sessions ; leurs files se ferment.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    /// Envoie `message` à toutes les sessions sauf `except`. Une session dont
    /// la file est pleine ou fermée est retirée, et son départ diffusé.
    pub(crate) fn broadcast(&mut self, except: Option<UserId>, message: &ServerMessage) {
        let mut pending = vec![(except, message.clone())];
        while let Some((except, message)) = pending.pop() {
            let failed: Vec<UserId> = self
                .entries
                .iter()
                .filter(|(id, _)| Some(**id) != except)
                .filter(|(_, entry)| entry.outbox.try_send(message.clone()).is_err())
                .map(|(id, _)| *id)
                .collect();
            for user_id in failed {
                self.entries.remove(&user_id);
                pending.push((Some(user_id), ServerMessage::UserDisconnected { user_id }));
            }
        }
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

    #[test]
    fn full_roster_refuses_new_identities_but_accepts_replacement() {
        let mut roster = Roster::new(1);
        let (tx, _rx) = mpsc::channel(1);
        roster.join(user(1), tx.clone()).unwrap();
        assert_eq!(roster.join(user(2), tx.clone()).unwrap_err(), ServerFull);
        let replaced = roster.join(user(1), tx).unwrap();
        assert!(replaced.replaced.is_some());
    }

    #[test]
    fn stale_leave_is_ignored() {
        let mut roster = Roster::new(5);
        let (tx, _rx) = mpsc::channel(1);
        let old = roster.join(user(1), tx.clone()).unwrap();
        let new = roster.join(user(1), tx).unwrap();
        assert!(!roster.leave(user(1).user_id, old.serial));
        assert!(roster.leave(user(1).user_id, new.serial));
        assert!(roster.users().is_empty());
    }

    #[test]
    fn disconnect_warns_the_target_and_announces_its_departure() {
        let mut roster = Roster::new(5);
        let (target_tx, mut target_rx) = mpsc::channel(8);
        let (other_tx, mut other_rx) = mpsc::channel(8);
        roster.join(user(1), target_tx).unwrap();
        roster.join(user(2), other_tx).unwrap();
        let reason = DisconnectReason::Kicked;
        assert!(roster.disconnect(user(1).user_id, reason));
        assert!(!roster.disconnect(user(1).user_id, reason));
        assert_eq!(
            target_rx.try_recv().unwrap(),
            ServerMessage::Disconnected { reason }
        );
        let gone = ServerMessage::UserDisconnected {
            user_id: user(1).user_id,
        };
        assert_eq!(other_rx.try_recv().unwrap(), gone);
        assert_eq!(roster.users(), vec![user(2)]);
    }

    #[test]
    fn send_to_reaches_only_the_target() {
        let mut roster = Roster::new(5);
        let (first_tx, mut first_rx) = mpsc::channel(8);
        let (second_tx, mut second_rx) = mpsc::channel(8);
        roster.join(user(1), first_tx).unwrap();
        roster.join(user(2), second_tx).unwrap();
        let message = ServerMessage::UserDisconnected {
            user_id: user(9).user_id,
        };
        roster.send_to(user(1).user_id, message.clone());
        assert_eq!(first_rx.try_recv().unwrap(), message);
        assert!(second_rx.try_recv().is_err());
    }

    #[test]
    fn slow_session_is_dropped_and_its_departure_announced() {
        let mut roster = Roster::new(5);
        let (slow_tx, _slow_rx) = mpsc::channel(1);
        let (fast_tx, mut fast_rx) = mpsc::channel(8);
        roster.join(user(1), slow_tx).unwrap();
        roster.join(user(2), fast_tx).unwrap();
        let message = ServerMessage::UserDisconnected {
            user_id: user(9).user_id,
        };
        roster.broadcast(None, &message);
        roster.broadcast(None, &message);
        assert_eq!(roster.users(), vec![user(2)]);
        assert_eq!(fast_rx.try_recv().unwrap(), message);
        assert_eq!(fast_rx.try_recv().unwrap(), message);
        let gone = ServerMessage::UserDisconnected {
            user_id: user(1).user_id,
        };
        assert_eq!(fast_rx.try_recv().unwrap(), gone);
    }
}
