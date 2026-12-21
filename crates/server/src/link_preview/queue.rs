//! The queue of the loads (F421), pure, the instant given by the caller:
//! 4 loads at once at most, 2 to a same domain, 2 to a same address, 32
//! demands waiting, 30 seconds of wait at most; beyond, the demand is
//! dropped without any connection.
//!
//! The addresses of a load are only known once its name is resolved, and
//! each step of a load (its link, every redirect, its thumbnail and their
//! redirects) has a host of its own: before each connection, the load
//! moves to the domain and the addresses of that step. A step that finds
//! one of them busy gives its place back and is parked until its
//! addresses, a place and its domain are free together. Its wait then
//! counts within the deadline of its load, which runs from the end of its
//! wait in the queue.

use std::collections::{HashMap, VecDeque};
use std::net::IpAddr;
use std::time::Duration;

use tokio::time::Instant;

use super::limits::Domain;

/// Loads at once, for the whole server.
pub(crate) const MAX_LOADS: usize = 4;
/// Loads at once to one domain.
pub(crate) const PER_DOMAIN: usize = 2;
/// Loads at once to one address.
pub(crate) const PER_ADDRESS: usize = 2;
/// Demands waiting at most, parked loads included.
pub(crate) const MAX_WAITING: usize = 32;
/// Longest wait of a demand in the queue.
pub(crate) const MAX_WAIT: Duration = Duration::from_secs(30);

/// A demand in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Ticket(u64);

/// What the queue says of a load whose addresses are known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Resolved {
    /// Its addresses are free: it connects now.
    Go,
    /// One of them is busy: it gave its place back and waits.
    Parked,
}

/// What a turn of the queue decided.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Turn {
    /// Demands whose load starts now.
    pub(crate) started: Vec<Ticket>,
    /// Parked loads that connect now.
    pub(crate) resumed: Vec<Ticket>,
    /// Demands that waited too long: dropped.
    pub(crate) expired: Vec<Ticket>,
}

#[derive(Debug)]
struct Waiting {
    ticket: Ticket,
    domain: Domain,
    since: Instant,
}

#[derive(Debug)]
struct Parked {
    ticket: Ticket,
    domain: Domain,
    addresses: Vec<IpAddr>,
}

/// A load holding a place: its domain, and its addresses once it connects.
#[derive(Debug)]
struct Running {
    domain: Domain,
    addresses: Vec<IpAddr>,
}

/// The queue.
#[derive(Debug, Default)]
pub(crate) struct Queue {
    next: u64,
    waiting: VecDeque<Waiting>,
    parked: VecDeque<Parked>,
    running: HashMap<Ticket, Running>,
    domains: HashMap<Domain, usize>,
    addresses: HashMap<IpAddr, usize>,
}

fn take<K: std::hash::Hash + Eq + Clone>(counts: &mut HashMap<K, usize>, key: &K) {
    *counts.entry(key.clone()).or_default() += 1;
}

fn give<K: std::hash::Hash + Eq>(counts: &mut HashMap<K, usize>, key: &K) {
    if let Some(count) = counts.get_mut(key) {
        *count = count.saturating_sub(1);
        if *count == 0 {
            counts.remove(key);
        }
    }
}

impl Queue {
    /// Puts a demand to `domain` in the queue at `now`; `None` when 32
    /// demands already wait.
    pub(crate) fn push(&mut self, domain: Domain, now: Instant) -> Option<Ticket> {
        if self.waiting.len() + self.parked.len() >= MAX_WAITING {
            return None;
        }
        self.next += 1;
        let ticket = Ticket(self.next);
        self.waiting.push_back(Waiting {
            ticket,
            domain,
            since: now,
        });
        Some(ticket)
    }

    fn domain_free(&self, domain: &Domain) -> bool {
        self.domains.get(domain).copied().unwrap_or(0) < PER_DOMAIN
    }

    fn addresses_free(&self, addresses: &[IpAddr]) -> bool {
        addresses
            .iter()
            .all(|address| self.addresses.get(address).copied().unwrap_or(0) < PER_ADDRESS)
    }

    fn place_free(&self) -> bool {
        self.running.len() < MAX_LOADS
    }

    /// Drops the demands that waited too long, then starts and resumes
    /// what the places allow: the parked loads first.
    pub(crate) fn turn(&mut self, now: Instant) -> Turn {
        let mut turn = Turn::default();
        self.waiting.retain(|waiting| {
            let expired = now.saturating_duration_since(waiting.since) >= MAX_WAIT;
            if expired {
                turn.expired.push(waiting.ticket);
            }
            !expired
        });
        let mut parked = std::mem::take(&mut self.parked);
        parked.retain(|load| {
            let free = self.place_free()
                && self.domain_free(&load.domain)
                && self.addresses_free(&load.addresses);
            if free {
                take(&mut self.domains, &load.domain);
                for address in &load.addresses {
                    take(&mut self.addresses, address);
                }
                let running = Running {
                    domain: load.domain.clone(),
                    addresses: load.addresses.clone(),
                };
                self.running.insert(load.ticket, running);
                turn.resumed.push(load.ticket);
            }
            !free
        });
        self.parked = parked;
        let mut waiting = std::mem::take(&mut self.waiting);
        waiting.retain(|demand| {
            let free = self.place_free() && self.domain_free(&demand.domain);
            if free {
                take(&mut self.domains, &demand.domain);
                let running = Running {
                    domain: demand.domain.clone(),
                    addresses: Vec::new(),
                };
                self.running.insert(demand.ticket, running);
                turn.started.push(demand.ticket);
            }
            !free
        });
        self.waiting = waiting;
        turn
    }

    /// The started load `ticket` is about to connect to `domain` at
    /// `addresses` (a step of its load): it gives back the domain and the
    /// addresses it held, then connects now if the new ones are free;
    /// otherwise it gives its place back and is parked.
    pub(crate) fn resolved(
        &mut self,
        ticket: Ticket,
        domain: Domain,
        mut addresses: Vec<IpAddr>,
    ) -> Resolved {
        addresses.sort_unstable();
        addresses.dedup();
        let Some(running) = self.running.remove(&ticket) else {
            return Resolved::Parked;
        };
        give(&mut self.domains, &running.domain);
        for address in &running.addresses {
            give(&mut self.addresses, address);
        }
        if !(self.domain_free(&domain) && self.addresses_free(&addresses)) {
            self.parked.push_back(Parked {
                ticket,
                domain,
                addresses,
            });
            return Resolved::Parked;
        }
        take(&mut self.domains, &domain);
        for address in &addresses {
            take(&mut self.addresses, address);
        }
        self.running.insert(ticket, Running { domain, addresses });
        Resolved::Go
    }

    /// The load `ticket` ended, or was dropped while parked: its place, its
    /// domain and its addresses are free.
    pub(crate) fn finish(&mut self, ticket: Ticket) {
        if let Some(running) = self.running.remove(&ticket) {
            give(&mut self.domains, &running.domain);
            for address in &running.addresses {
                give(&mut self.addresses, address);
            }
        }
        self.parked.retain(|load| load.ticket != ticket);
        self.waiting.retain(|demand| demand.ticket != ticket);
    }

    /// When the oldest waiting demand expires, if any.
    pub(crate) fn next_expiry(&self) -> Option<Instant> {
        self.waiting.front().map(|demand| demand.since + MAX_WAIT)
    }

    /// Loads holding a place, and demands waiting (parked included).
    #[cfg(test)]
    pub(crate) fn sizes(&self) -> (usize, usize) {
        (self.running.len(), self.waiting.len() + self.parked.len())
    }
}

#[cfg(test)]
#[path = "queue_tests.rs"]
mod tests;
