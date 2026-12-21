//! Limits of the link previews against abuse, pure and in memory only, the
//! instant given by the caller: the loads of each member per minute
//! (F420), and the failures of the last minutes, by link and by domain
//! (F422). Lost at a restart, without consequence.

use std::collections::{HashMap, VecDeque};
use std::hash::Hash;
use std::net::IpAddr;

use disvoice_protocol::{Timestamp, UserId};

/// Loads a member may start in [`RATE_WINDOW_MS`] (F420).
pub(crate) const LOADS_PER_MINUTE: usize = 5;
/// Window of the member rate: one minute.
const RATE_WINDOW_MS: i64 = 60_000;
/// How long a failed link, or a closed domain, is left alone (F422).
const FAILURE_MS: i64 = 5 * 60_000;
/// Failures of a domain within [`FAILURE_MS`] that close it.
const STRIKES: usize = 3;
/// Failed links remembered at most.
const MAX_FAILED_LINKS: usize = 1024;
/// Domains whose failures are counted at most.
const MAX_STRUCK_DOMAINS: usize = 1024;
/// Closed domains remembered at most, apart from the links.
const MAX_CLOSED_DOMAINS: usize = 256;

/// The domain of a host (F421): its two last labels (`a.b.example.com` is
/// `example.com`), without any list of public suffixes; for an address,
/// the address itself.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Domain(String);

impl Domain {
    /// Domain of `host`: lowercase ASCII without a final dot, an IPv6
    /// between brackets.
    pub(crate) fn of(host: &str) -> Self {
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        if let Ok(address) = bare.parse::<IpAddr>() {
            return Self(address.to_string());
        }
        let mut labels = host.rsplitn(3, '.');
        let domain = match (labels.next(), labels.next()) {
            (Some(last), Some(before)) => format!("{before}.{last}"),
            (Some(last), None) => last.to_owned(),
            (None, _) => String::new(),
        };
        Self(domain)
    }
}

/// Loads of each member over the last minute, all sessions and places
/// together (F420).
#[derive(Debug, Default)]
pub(crate) struct MemberRate {
    loads: HashMap<UserId, VecDeque<Timestamp>>,
}

impl MemberRate {
    /// May `user` start a load at `at`? Nothing is counted.
    pub(crate) fn allows(&self, user: UserId, at: Timestamp) -> bool {
        let since = at.0.saturating_sub(RATE_WINDOW_MS);
        let recent = self
            .loads
            .get(&user)
            .map_or(0, |loads| loads.iter().filter(|t| t.0 > since).count());
        recent < LOADS_PER_MINUTE
    }

    /// Counts a load of `user` at `at` if they may start one; `false`
    /// otherwise. The members without a load in the last minute are
    /// forgotten.
    pub(crate) fn take(&mut self, user: UserId, at: Timestamp) -> bool {
        let since = at.0.saturating_sub(RATE_WINDOW_MS);
        self.loads.retain(|_, loads| {
            loads.retain(|t| t.0 > since);
            !loads.is_empty()
        });
        let loads = self.loads.entry(user).or_default();
        if loads.len() >= LOADS_PER_MINUTE {
            return false;
        }
        loads.push_back(at);
        true
    }
}

/// A map of at most `capacity` keys; beyond, the oldest key inserted goes.
#[derive(Debug)]
struct Bounded<K, V> {
    values: HashMap<K, V>,
    order: VecDeque<K>,
    capacity: usize,
}

impl<K: Clone + Eq + Hash, V> Bounded<K, V> {
    fn new(capacity: usize) -> Self {
        Self {
            values: HashMap::new(),
            order: VecDeque::new(),
            capacity,
        }
    }

    fn get(&self, key: &K) -> Option<&V> {
        self.values.get(key)
    }

    fn get_mut(&mut self, key: &K) -> Option<&mut V> {
        self.values.get_mut(key)
    }

    fn insert(&mut self, key: K, value: V) {
        if let Some(slot) = self.values.get_mut(&key) {
            *slot = value;
            return;
        }
        while self.values.len() >= self.capacity {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.values.remove(&oldest);
        }
        self.order.push_back(key.clone());
        self.values.insert(key, value);
    }

    fn remove(&mut self, key: &K) {
        if self.values.remove(key).is_some() {
            self.order.retain(|kept| kept != key);
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.values.len().max(self.order.len())
    }
}

/// Failures of the last minutes (F422): a failed link is not loaded again
/// for 5 minutes; a domain that failed 3 times in 5 minutes is closed for 5
/// minutes. Bounded; the closed domains have their own place.
#[derive(Debug)]
pub(crate) struct Failures {
    /// Normalized address of a link -> when it failed.
    links: Bounded<String, Timestamp>,
    /// Domain -> its recent failures of a site.
    strikes: Bounded<Domain, Vec<Timestamp>>,
    /// Domain -> end of its closing.
    closed: Bounded<Domain, Timestamp>,
}

impl Default for Failures {
    fn default() -> Self {
        Self {
            links: Bounded::new(MAX_FAILED_LINKS),
            strikes: Bounded::new(MAX_STRUCK_DOMAINS),
            closed: Bounded::new(MAX_CLOSED_DOMAINS),
        }
    }
}

impl Failures {
    /// Did the link of this normalized address fail less than 5 minutes
    /// before `now`?
    pub(crate) fn link_failed(&self, address: &str, now: Timestamp) -> bool {
        self.links
            .get(&address.to_owned())
            .is_some_and(|failed| now.0 < failed.0.saturating_add(FAILURE_MS))
    }

    /// Is `domain` closed at `now`?
    pub(crate) fn domain_closed(&self, domain: &Domain, now: Timestamp) -> bool {
        self.closed.get(domain).is_some_and(|until| now.0 < until.0)
    }

    /// Notes that the link of this normalized address failed at `now`.
    pub(crate) fn link(&mut self, address: &str, now: Timestamp) {
        self.links.insert(address.to_owned(), now);
    }

    /// Notes that a site of `domain` did not answer at `now` (connection,
    /// deadline, TLS): the third time in 5 minutes closes the domain.
    pub(crate) fn strike(&mut self, domain: &Domain, now: Timestamp) {
        let since = now.0.saturating_sub(FAILURE_MS);
        let mut struck = self.strikes.get(domain).cloned().unwrap_or_default();
        struck.retain(|t| t.0 > since);
        struck.push(now);
        if struck.len() >= STRIKES {
            self.strikes.remove(domain);
            self.closed
                .insert(domain.clone(), Timestamp(now.0.saturating_add(FAILURE_MS)));
        } else if let Some(slot) = self.strikes.get_mut(domain) {
            *slot = struck;
        } else {
            self.strikes.insert(domain.clone(), struck);
        }
    }

    /// Entries kept: links, struck domains, closed domains.
    #[cfg(test)]
    fn sizes(&self) -> (usize, usize, usize) {
        (self.links.len(), self.strikes.len(), self.closed.len())
    }
}

#[cfg(test)]
#[path = "limits_tests.rs"]
mod tests;
