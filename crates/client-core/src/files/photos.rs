//! Profile pictures held in memory (F300, F301): their encoded bytes, as
//! the server sent them, one per member of each server (fallback 2 of
//! T100). The model says which members the screen shows, most important
//! first; their pictures are fetched in that order, at most
//! [`IN_FLIGHT`] at once per server, the next one at each arrival, within
//! a budget of [`BUDGET_BYTES`] encoded bytes for all servers. Beyond it,
//! the members show their initials. A picture no longer shown stays while
//! there is room; when an arrival passes the budget, the pictures shown
//! longest ago leave first, the least important of them first, never one
//! on screen. Nothing is written to the disk. A picture whose member has
//! another one since leaves at once.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

use disvoice_protocol::{AvatarId, MAX_AVATAR_BYTES, UserId};

use super::photo_failures::{Failures, FetchFailure};
use crate::app::PhotoKey;
use crate::servers::ServerId;

/// Encoded bytes of the pictures kept, all servers together.
pub(crate) const BUDGET_BYTES: usize = 16 << 20;
/// Pictures kept at most, whatever their weight.
pub(crate) const MAX_PHOTOS: usize = 512;
/// Pictures fetched at once per server, at most; the engine runs as many.
pub(crate) const IN_FLIGHT: usize = 2;
/// Room a fetch needs: the largest picture the server sends.
const ROOM: usize = MAX_AVATAR_BYTES as usize;

/// A member of a server.
pub(crate) type Member = (ServerId, UserId);

/// A fetch to start or to stop, for the engine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PhotoChange {
    Fetch(ServerId, AvatarId),
    Cancel(ServerId, AvatarId),
}

/// How a fetch ended without its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Failed: see [`FetchFailure`].
    Failed(FetchFailure),
    /// The file session of its server ended, or was refused (`401`):
    /// nothing more is asked of that server before it is open again.
    Lost,
}

#[derive(Debug, Clone)]
enum Held {
    /// Being fetched.
    Asked,
    /// Its encoded bytes.
    Loaded(Arc<[u8]>),
}

#[derive(Debug, Clone)]
struct Entry {
    avatar: AvatarId,
    /// Its key for the screen, made once.
    key: PhotoKey,
    held: Held,
    /// When the screen last showed it, and its place then.
    seen: u64,
    rank: usize,
}

impl Entry {
    fn loaded(&self) -> usize {
        match &self.held {
            Held::Asked => 0,
            Held::Loaded(bytes) => bytes.len(),
        }
    }
}

/// What a pass of [`Photos::want`] reads besides the members wanted.
pub(crate) struct Pass<F: Fn(ServerId) -> bool> {
    pub(crate) now: Instant,
    /// Is the file session of this server open?
    pub(crate) open: F,
}

/// Pictures of the members, all servers together.
#[derive(Debug, Clone, Default)]
pub(crate) struct Photos {
    entries: HashMap<Member, Entry>,
    failures: Failures,
    /// Servers whose session was lost, until it is open again.
    paused: HashSet<ServerId>,
    clock: u64,
    /// Something changed since the last pass: an arrival, a failure.
    dirty: bool,
}

impl Photos {
    /// Is a pass needed now, the members wanted being the same?
    pub(crate) fn needs_pass(&mut self, now: Instant) -> bool {
        self.failures.due(now) | self.dirty
    }

    /// The screen shows these members, with their picture, the most
    /// important first: the first not held is fetched where a place is
    /// free. The changes to make, in order.
    pub(crate) fn want<F: Fn(ServerId) -> bool>(
        &mut self,
        wanted: &[(Member, &AvatarId)],
        pass: &Pass<F>,
    ) -> Vec<PhotoChange> {
        self.clock += 1;
        self.dirty = false;
        self.failures.keep_wanted(|server, avatar| {
            wanted
                .iter()
                .any(|((at, _), a)| *at == server && *a == avatar)
        });
        let mut changes = Vec::new();
        let mut shown = HashSet::new();
        let mut weight = 0;
        for (member, avatar) in wanted {
            if self.paused.contains(&member.0) || shown.contains(member) {
                continue;
            }
            // On its way, a picture counts as large as it may be.
            let held = self.held(*member, avatar);
            let cost = held.flatten().unwrap_or(ROOM);
            if weight + cost > BUDGET_BYTES {
                break;
            }
            let rank = shown.len();
            shown.insert(*member);
            match held {
                Some(_) => {
                    weight += cost;
                    self.seen(*member, rank);
                }
                None if self.fetch((*member, rank), avatar, pass, &mut changes) => weight += cost,
                None => {}
            }
        }
        self.drop_spares(&shown, &mut changes);
        changes
    }

    /// `member`'s picture `avatar`, if held: its bytes once arrived.
    fn held(&self, member: Member, avatar: &AvatarId) -> Option<Option<usize>> {
        let entry = self
            .entries
            .get(&member)
            .filter(|at| at.avatar == *avatar)?;
        Some(matches!(entry.held, Held::Loaded(_)).then(|| entry.loaded()))
    }

    fn seen(&mut self, member: Member, rank: usize) {
        if let Some(entry) = self.entries.get_mut(&member) {
            (entry.seen, entry.rank) = (self.clock, rank);
        }
    }

    /// `member`'s picture is fetched if its server has a free place and
    /// it did not fail; a former picture leaves. `true` if it is fetched.
    fn fetch<F: Fn(ServerId) -> bool>(
        &mut self,
        (member, rank): (Member, usize),
        avatar: &AvatarId,
        pass: &Pass<F>,
        changes: &mut Vec<PhotoChange>,
    ) -> bool {
        if let Some(former) = self.entries.remove(&member) {
            cancel(member.0, former, changes);
        }
        let server = member.0;
        let flying = self
            .entries
            .iter()
            .filter(|((at, _), entry)| *at == server && matches!(entry.held, Held::Asked))
            .count();
        if flying >= IN_FLIGHT
            || !(pass.open)(server)
            || !self.failures.allows(server, avatar, pass.now)
        {
            return false;
        }
        let entry = Entry {
            avatar: avatar.clone(),
            key: PhotoKey::of(server, avatar),
            held: Held::Asked,
            seen: self.clock,
            rank,
        };
        self.entries.insert(member, entry);
        changes.push(PhotoChange::Fetch(server, avatar.clone()));
        true
    }

    /// The fetches of pictures no longer shown stop; spares leave while
    /// the budget or the bound is passed.
    fn drop_spares(&mut self, shown: &HashSet<Member>, changes: &mut Vec<PhotoChange>) {
        let asked: Vec<Member> = self
            .entries
            .iter()
            .filter(|(member, entry)| !shown.contains(member) && matches!(entry.held, Held::Asked))
            .map(|(member, _)| *member)
            .collect();
        for member in asked {
            if let Some(entry) = self.entries.remove(&member) {
                cancel(member.0, entry, changes);
            }
        }
        self.evict();
    }

    /// While the pictures kept pass the budget or the bound, the one shown
    /// longest ago leaves, the least important first; never one shown by
    /// the last pass.
    fn evict(&mut self) {
        let mut weight: usize = self.entries.values().map(Entry::loaded).sum();
        while weight > BUDGET_BYTES || self.entries.len() > MAX_PHOTOS {
            let oldest = self
                .entries
                .iter()
                .filter(|(_, entry)| {
                    entry.seen < self.clock && matches!(entry.held, Held::Loaded(_))
                })
                .min_by_key(|(member, entry)| (entry.seen, Reverse(entry.rank), **member))
                .map(|(member, _)| *member);
            let Some(entry) = oldest.and_then(|oldest| self.entries.remove(&oldest)) else {
                break;
            };
            weight -= entry.loaded();
        }
    }

    /// The bytes of a picture arrived; dropped if it is no longer awaited.
    /// Spares leave if it passes the budget, by its real weight.
    pub(crate) fn arrived(&mut self, server: ServerId, avatar: &AvatarId, bytes: Arc<[u8]>) {
        self.dirty = true;
        self.failures.forget(server, avatar);
        if let Some(entry) = self.awaited(server, avatar) {
            entry.held = Held::Loaded(bytes);
        }
        self.evict();
    }

    /// A fetch ended without its bytes: its member shows their initials.
    /// The changes to make.
    pub(crate) fn ended(
        &mut self,
        (server, avatar): (ServerId, &AvatarId),
        outcome: Outcome,
        now: Instant,
    ) -> Vec<PhotoChange> {
        self.dirty = true;
        self.entries.retain(|member, entry| {
            member.0 != server || entry.avatar != *avatar || !matches!(entry.held, Held::Asked)
        });
        match outcome {
            Outcome::Failed(failure) => {
                self.failures.add((server, avatar), failure, now);
                Vec::new()
            }
            // Nothing more is asked of it before its session is open
            // again; its fetches on their way stop.
            Outcome::Lost => {
                self.paused.insert(server);
                self.remove_where(|at, entry| at.0 == server && matches!(entry.held, Held::Asked))
            }
        }
    }

    fn awaited(&mut self, server: ServerId, avatar: &AvatarId) -> Option<&mut Entry> {
        self.entries.iter_mut().find_map(|(member, entry)| {
            let awaited =
                member.0 == server && entry.avatar == *avatar && matches!(entry.held, Held::Asked);
            awaited.then_some(entry)
        })
    }

    /// The file session of `server` is open again: it may be asked.
    pub(crate) fn resumed(&mut self, server: ServerId) {
        self.dirty |= self.paused.remove(&server);
    }

    /// A new session of `server` began: its failures are forgotten, and
    /// the pictures whose member has another one leave; `current` gives
    /// the picture of a member the online list confirms, `None` for one
    /// it does not (its picture is checked where it is shown).
    pub(crate) fn session_began(
        &mut self,
        server: ServerId,
        current: impl Fn(UserId) -> Option<Option<AvatarId>>,
    ) -> Vec<PhotoChange> {
        self.dirty = true;
        self.paused.remove(&server);
        self.failures.retain(|at| at != server);
        self.remove_where(|(at, user), entry| {
            *at == server && current(*user).is_some_and(|now| now.as_ref() != Some(&entry.avatar))
        })
    }

    /// `member` has another picture, or none: the former leaves at once,
    /// online or not.
    pub(crate) fn changed(
        &mut self,
        member: Member,
        avatar: Option<&AvatarId>,
    ) -> Vec<PhotoChange> {
        self.remove_where(|at, entry| *at == member && Some(&entry.avatar) != avatar)
    }

    /// Every picture of the servers for which `keep` is false leaves,
    /// their failures with them: a server removed from the list, or whose
    /// pictures are disabled (F312).
    pub(crate) fn retain_servers(&mut self, keep: impl Fn(ServerId) -> bool) -> Vec<PhotoChange> {
        self.failures.retain(&keep);
        self.paused.retain(|server| keep(*server));
        self.remove_where(|member, _| !keep(member.0))
    }

    /// Every picture leaves ("Hide profile pictures", F301).
    pub(crate) fn clear(&mut self) -> Vec<PhotoChange> {
        self.failures.clear();
        self.remove_where(|_, _| true)
    }

    /// The entries for which `stale` is true leave; something changed if
    /// one did.
    fn remove_where(&mut self, stale: impl Fn(&Member, &Entry) -> bool) -> Vec<PhotoChange> {
        let gone: Vec<Member> = self
            .entries
            .iter()
            .filter(|(member, entry)| stale(member, entry))
            .map(|(member, _)| *member)
            .collect();
        let mut changes = Vec::new();
        for member in gone {
            if let Some(entry) = self.entries.remove(&member) {
                self.dirty = true;
                cancel(member.0, entry, &mut changes);
            }
        }
        changes
    }

    /// Is a picture waiting to be tried again?
    pub(crate) fn retry_waiting(&self) -> bool {
        self.failures.waiting()
    }

    /// The key of the picture of `member`, if it is in memory and is
    /// `expected`, the one the state gives them there.
    pub(crate) fn shown(&self, member: Member, expected: &AvatarId) -> Option<&PhotoKey> {
        match self.entries.get(&member) {
            Some(Entry {
                avatar,
                key,
                held: Held::Loaded(_),
                ..
            }) if avatar == expected => Some(key),
            Some(_) | None => None,
        }
    }

    /// The pictures in memory, by key.
    pub(crate) fn loaded(&self) -> impl Iterator<Item = (&PhotoKey, &Arc<[u8]>)> {
        self.entries.values().filter_map(|entry| match &entry.held {
            Held::Loaded(bytes) => Some((&entry.key, bytes)),
            Held::Asked => None,
        })
    }

    /// Pictures asked for or kept.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    /// Bytes of the pictures kept.
    #[cfg(test)]
    pub(crate) fn kept_bytes(&self) -> usize {
        self.entries.values().map(Entry::loaded).sum()
    }
}

/// A picture leaves: its fetch stops if it was on its way.
fn cancel(server: ServerId, entry: Entry, changes: &mut Vec<PhotoChange>) {
    match entry.held {
        Held::Asked => changes.push(PhotoChange::Cancel(server, entry.avatar)),
        Held::Loaded(_) => {}
    }
}

#[cfg(test)]
#[path = "photos_tests.rs"]
mod tests;
