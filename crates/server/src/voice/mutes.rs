//! Micros coupés par un admin (F108, F109), en logique pure : chaque ordre
//! porte le numéro de son écriture en base, et un ordre plus ancien que le
//! dernier appliqué à cet utilisateur est ignoré. Base et relais finissent
//! donc dans le même état, même si deux admins agissent en même temps.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use disvoice_protocol::{ServerMute, UserId};

/// Numéro d'une écriture de coupure, croissant dans l'ordre des écritures
/// en base. 0 : l'état lu au démarrage.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MuteRevision(u64);

/// Distributeur des numéros, à appeler dans le thread de la base juste
/// après l'écriture.
#[derive(Debug, Clone, Default)]
pub(crate) struct MuteRevisions(Arc<AtomicU64>);

impl MuteRevisions {
    /// Numéro suivant (le premier vaut 1).
    pub(crate) fn next(&self) -> MuteRevision {
        MuteRevision(self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

/// Coupures connues du relais.
#[derive(Debug, Default)]
pub(crate) struct Mutes {
    muted: HashSet<UserId>,
    revisions: HashMap<UserId, MuteRevision>,
}

impl Mutes {
    /// Coupures lues en base au démarrage.
    pub(crate) fn new(muted: HashSet<UserId>) -> Self {
        Self {
            muted,
            revisions: HashMap::new(),
        }
    }

    /// Applique l'ordre numéroté `revision` ; `false` s'il est plus ancien
    /// que le dernier appliqué à cet utilisateur (rien ne change alors).
    pub(crate) fn apply(
        &mut self,
        user: UserId,
        state: ServerMute,
        revision: MuteRevision,
    ) -> bool {
        if self
            .revisions
            .get(&user)
            .is_some_and(|known| *known >= revision)
        {
            return false;
        }
        self.revisions.insert(user, revision);
        match state {
            ServerMute::Muted => self.muted.insert(user),
            ServerMute::Unmuted => self.muted.remove(&user),
        };
        true
    }

    /// Cet utilisateur est-il coupé ?
    pub(crate) fn contains(&self, user: UserId) -> bool {
        self.muted.contains(&user)
    }

    /// Utilisateurs coupés.
    pub(crate) fn set(&self) -> &HashSet<UserId> {
        &self.muted
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deux admins : coupure écrite en 2, rétablissement écrit en 1 mais
    /// arrivé après ; le relais garde l'état de la dernière écriture.
    #[test]
    fn an_older_order_arriving_late_is_ignored() {
        let user = UserId::new(1).unwrap();
        let revisions = MuteRevisions::default();
        let (first, second) = (revisions.next(), revisions.next());
        let mut mutes = Mutes::default();
        assert!(mutes.apply(user, ServerMute::Muted, second));
        assert!(!mutes.apply(user, ServerMute::Unmuted, first));
        assert!(mutes.contains(user));
        let third = revisions.next();
        assert!(mutes.apply(user, ServerMute::Unmuted, third));
        assert!(!mutes.contains(user));
        let other = UserId::new(2).unwrap();
        assert!(
            mutes.apply(other, ServerMute::Muted, first),
            "par utilisateur"
        );
    }
}
