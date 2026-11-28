//! Liste des sessions en ligne : logique pure, sans tâche ni réseau. Chaque
//! diffusion est filtrée par destinataire selon sa portée.

use std::collections::HashMap;

use disvoice_protocol::{DisconnectReason, OnlineUser, Role, ServerMessage, UserId};
use tokio::sync::mpsc;

use super::scope::{LayoutRevision, Policies, Scope};
use crate::rights::{self, HistoryFloor, Viewer};
use crate::server_info::Layout;

/// File d'envoi d'une session.
pub(crate) type Outbox = mpsc::Sender<ServerMessage>;

/// Nombre maximal d'utilisateurs connectés atteint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("serveur plein")]
pub(crate) struct ServerFull;

/// Utilisateur d'une session en ligne, avec ce qui décide de ce qu'il voit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OnlineSession {
    /// Utilisateur tel qu'annoncé aux autres.
    pub(crate) user: OnlineUser,
    /// Plancher d'historique.
    pub(crate) history_floor: HistoryFloor,
}

impl OnlineSession {
    /// Ce que voit cette session.
    pub(crate) fn viewer(&self) -> Viewer {
        Viewer {
            role: self.user.role,
            history_floor: self.history_floor,
        }
    }
}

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
    session: OnlineSession,
    outbox: Outbox,
}

/// Sessions en ligne, une par identité.
#[derive(Debug)]
pub(crate) struct Roster {
    max_users: usize,
    next_serial: u64,
    entries: HashMap<UserId, Entry>,
    policies: Policies,
}

impl Roster {
    /// Liste vide, limitée à `max_users` sessions, avec la disposition
    /// courante des canaux.
    pub(crate) fn new(max_users: usize, layout: &Layout) -> Self {
        Self {
            max_users,
            next_serial: 1,
            entries: HashMap::new(),
            policies: Policies::from_layout(layout),
        }
    }

    /// Inscrit une session ; remplace celle de la même identité, sans
    /// compter dans la limite.
    pub(crate) fn join(
        &mut self,
        session: OnlineSession,
        outbox: Outbox,
    ) -> Result<Joined, ServerFull> {
        let user_id = session.user.user_id;
        let already_online = self.entries.contains_key(&user_id);
        if !already_online && self.entries.len() >= self.max_users {
            return Err(ServerFull);
        }
        let serial = self.next_serial;
        self.next_serial += 1;
        let entry = Entry {
            serial,
            session,
            outbox,
        };
        let replaced = self.entries.insert(user_id, entry).map(|old| old.outbox);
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
                entry.session.user.role = role;
                true
            }
            None => false,
        }
    }

    /// Sessions en ligne, par identifiant croissant.
    pub(crate) fn sessions(&self) -> Vec<OnlineSession> {
        let mut sessions: Vec<OnlineSession> = self
            .entries
            .values()
            .map(|entry| entry.session.clone())
            .collect();
        sessions.sort_by_key(|session| session.user.user_id);
        sessions
    }

    /// Utilisateurs en ligne, par identifiant croissant.
    pub(crate) fn users(&self) -> Vec<OnlineUser> {
        self.sessions()
            .into_iter()
            .map(|session| session.user)
            .collect()
    }

    /// Envoie `message` à la seule session de `user_id`.
    pub(crate) fn send_to(&mut self, user_id: UserId, message: ServerMessage) {
        deliver(&mut self.entries, |id, _| {
            (id == user_id).then(|| message.clone())
        });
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

    /// Envoie `message` à toutes les sessions sauf `except`.
    pub(crate) fn broadcast(&mut self, except: Option<UserId>, message: &ServerMessage) {
        deliver(&mut self.entries, |id, _| {
            (Some(id) != except).then(|| message.clone())
        });
    }

    /// Envoie `message` aux seules sessions admises par `scope`.
    pub(crate) fn broadcast_to(&mut self, scope: Scope, message: &ServerMessage) {
        let policies = &self.policies;
        deliver(&mut self.entries, |_, session| {
            policies
                .admits(session.viewer(), scope)
                .then(|| message.clone())
        });
    }

    /// Nouvelle disposition : chaque session reçoit `layout_changed` avec
    /// les seuls canaux qu'elle voit. Une disposition périmée est ignorée.
    pub(crate) fn publish_layout(&mut self, layout: &Layout, revision: LayoutRevision) {
        if !self.policies.update(layout, revision) {
            return;
        }
        deliver(&mut self.entries, |_, session| {
            let visible = rights::visible_layout(session.user.role, layout);
            Some(ServerMessage::LayoutChanged {
                categories: visible.categories,
                channels: visible.channels,
            })
        });
    }
}

/// Envoie à chaque session le message que `message_for` lui destine. Une
/// session dont la file est pleine ou fermée est retirée, et son départ
/// diffusé à toutes les autres.
fn deliver<F>(entries: &mut HashMap<UserId, Entry>, message_for: F)
where
    F: Fn(UserId, &OnlineSession) -> Option<ServerMessage>,
{
    let mut failed: Vec<UserId> = entries
        .iter()
        .filter(|(id, entry)| {
            message_for(**id, &entry.session)
                .is_some_and(|message| entry.outbox.try_send(message).is_err())
        })
        .map(|(id, _)| *id)
        .collect();
    while let Some(user_id) = failed.pop() {
        if entries.remove(&user_id).is_none() {
            continue;
        }
        let gone = ServerMessage::UserDisconnected { user_id };
        failed.extend(
            entries
                .iter()
                .filter(|(_, entry)| entry.outbox.try_send(gone.clone()).is_err())
                .map(|(id, _)| *id),
        );
    }
}

#[cfg(test)]
mod tests;
