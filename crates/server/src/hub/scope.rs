//! Portée d'une diffusion et politique des canaux connue du registre :
//! logique pure. Qui reçoit quoi est décidé par les fonctions de `rights`.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{ChannelId, MessageId, UserId};

use crate::rights::{self, ChannelPolicy, Viewer};
use crate::server_info::Layout;

/// À qui s'adresse une diffusion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Toutes les sessions (utilisateurs, nom du serveur…).
    Everyone,
    /// Les sessions qui voient ce canal et son vocal (présences, « qui
    /// parle », partages), invité compris (F110).
    Channel(ChannelId),
    /// Départ du vocal (F136) : les sessions qui voient ce canal, plus
    /// celle de l'utilisateur qui part, une seule fois même s'il voit
    /// encore le canal.
    Departure {
        /// Canal quitté.
        channel: ChannelId,
        /// Utilisateur qui part.
        user: UserId,
    },
    /// Les sessions qui peuvent lire ce message (chat).
    Message {
        /// Canal du message.
        channel: ChannelId,
        /// Message concerné.
        id: MessageId,
    },
}

/// Numéro d'une disposition, croissant dans l'ordre des écritures en base.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct LayoutRevision(u64);

/// Distributeur des numéros de disposition, à appeler dans le thread de la
/// base juste après l'écriture : deux modifications concurrentes ne peuvent
/// pas laisser au registre une politique périmée.
#[derive(Debug, Clone, Default)]
pub(crate) struct LayoutRevisions(Arc<AtomicU64>);

impl LayoutRevisions {
    /// Numéro suivant (le premier vaut 1 ; 0 est la disposition de départ).
    pub(crate) fn next(&self) -> LayoutRevision {
        LayoutRevision(self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

/// Politique de chaque canal, tenue à jour à chaque nouvelle disposition.
///
/// Un canal supprimé garde sa dernière politique : ses derniers événements
/// (départs du vocal) restent filtrés comme avant. Un canal jamais vu n'est
/// montré à personne.
#[derive(Debug, Default)]
pub(crate) struct Policies {
    channels: HashMap<ChannelId, ChannelPolicy>,
    revision: LayoutRevision,
}

impl Policies {
    /// Politiques de la disposition de départ.
    pub(crate) fn from_layout(layout: &Layout) -> Self {
        let mut policies = Self::default();
        policies.insert(layout);
        policies
    }

    /// Reprend la politique de chaque canal de `layout`, sauf si une
    /// disposition plus récente est déjà connue ; rend `false` alors.
    pub(crate) fn update(&mut self, layout: &Layout, revision: LayoutRevision) -> bool {
        if revision <= self.revision {
            return false;
        }
        self.revision = revision;
        self.insert(layout);
        true
    }

    fn insert(&mut self, layout: &Layout) {
        for channel in &layout.channels {
            self.channels.insert(channel.id, ChannelPolicy::of(channel));
        }
    }

    /// Politique connue de ce canal.
    pub(crate) fn policy(&self, channel: ChannelId) -> Option<ChannelPolicy> {
        self.channels.get(&channel).copied()
    }

    /// La session de `user`, vue comme `viewer`, doit-elle recevoir une
    /// diffusion de cette portée ?
    pub(crate) fn admits(&self, user: UserId, viewer: Viewer, scope: Scope) -> bool {
        match scope {
            Scope::Everyone => true,
            Scope::Channel(channel) => self.sees_voice(viewer, channel),
            Scope::Departure {
                channel,
                user: leaving,
            } => user == leaving || self.sees_voice(viewer, channel),
            Scope::Message { channel, id } => self
                .channels
                .get(&channel)
                .is_some_and(|policy| rights::can_read_message(viewer, *policy, id)),
        }
    }

    fn sees_voice(&self, viewer: Viewer, channel: ChannelId) -> bool {
        self.channels
            .get(&channel)
            .is_some_and(|policy| rights::can_see_voice(viewer, channel, policy.audience))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rights::HistoryFloor;
    use disvoice_protocol::{
        ChannelAudience, ChannelInfo, ChannelKind, ChannelName, HistoryMode, Position, Role,
    };

    fn channel(id: u64, audience: ChannelAudience, history: HistoryMode) -> ChannelInfo {
        ChannelInfo {
            id: ChannelId::new(id).unwrap(),
            category_id: None,
            name: ChannelName::new(format!("c{id}")).unwrap(),
            kind: ChannelKind::Text,
            position: Position(0),
            history,
            audience,
            formatting: disvoice_protocol::ChannelFormatting::Enabled,
        }
    }

    fn viewer(role: Role, floor: u64) -> Viewer {
        Viewer::new(role, HistoryFloor::new(floor))
    }

    fn other() -> UserId {
        UserId::new(99).unwrap()
    }

    fn layout(reserved: ChannelAudience) -> Layout {
        Layout {
            categories: Vec::new(),
            channels: vec![
                channel(1, ChannelAudience::Everyone, HistoryMode::SinceJoin),
                channel(2, reserved, HistoryMode::Full),
            ],
        }
    }

    #[test]
    fn scopes_follow_the_rights_of_each_viewer() {
        let policies = Policies::from_layout(&layout(ChannelAudience::Admins));
        let (member, admin) = (viewer(Role::Member, 5), viewer(Role::Admin, 5));
        let public = ChannelId::new(1).unwrap();
        let reserved = ChannelId::new(2).unwrap();
        let message = |channel, id| Scope::Message {
            channel,
            id: MessageId::new(id).unwrap(),
        };
        assert!(policies.admits(other(), member, Scope::Everyone));
        assert!(policies.admits(other(), member, Scope::Channel(public)));
        assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
        assert!(policies.admits(other(), admin, Scope::Channel(reserved)));
        // Plancher : depuis l'arrivée dans le canal 1, complet dans le 2.
        assert!(!policies.admits(other(), member, message(public, 5)));
        assert!(policies.admits(other(), member, message(public, 6)));
        assert!(!policies.admits(other(), member, message(reserved, 1)));
        assert!(policies.admits(other(), admin, message(reserved, 1)));
        // Invité du canal réservé : son vocal, pas son chat (F110).
        let guest = Viewer {
            guest: Some(reserved),
            ..member
        };
        assert!(policies.admits(other(), guest, Scope::Channel(reserved)));
        assert!(!policies.admits(other(), guest, message(reserved, 9)));
    }

    #[test]
    fn unknown_channels_reach_nobody_and_deleted_ones_keep_their_policy() {
        let mut policies = Policies::from_layout(&layout(ChannelAudience::Admins));
        let member = viewer(Role::Member, 0);
        let unknown = ChannelId::new(9).unwrap();
        assert!(!policies.admits(other(), member, Scope::Channel(unknown)));
        let revisions = LayoutRevisions::default();
        assert!(policies.update(&Layout::default(), revisions.next()));
        let reserved = ChannelId::new(2).unwrap();
        assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
        let public = revisions.next();
        let stale = revisions.next();
        assert!(policies.update(&layout(ChannelAudience::Everyone), public));
        assert!(policies.admits(other(), member, Scope::Channel(reserved)));
        // Une disposition plus ancienne arrivée en retard est ignorée.
        assert!(!policies.update(&layout(ChannelAudience::Admins), public));
        assert!(policies.update(&layout(ChannelAudience::Admins), stale));
        assert!(!policies.admits(other(), member, Scope::Channel(reserved)));
    }

    /// Qui perd l'accès au canal apprend son propre départ, et une seule
    /// fois s'il le voit encore (disposition pas encore reçue, course).
    #[test]
    fn departures_reach_the_leaving_user_exactly_once() {
        let policies = Policies::from_layout(&layout(ChannelAudience::Admins));
        let reserved = ChannelId::new(2).unwrap();
        let (leaving, member) = (UserId::new(7).unwrap(), viewer(Role::Member, 0));
        let departure = Scope::Departure {
            channel: reserved,
            user: leaving,
        };
        assert!(policies.admits(leaving, member, departure));
        assert!(!policies.admits(other(), member, departure));
        assert!(policies.admits(other(), viewer(Role::Admin, 0), departure));
        assert!(policies.admits(leaving, viewer(Role::Admin, 0), departure));
    }
}
