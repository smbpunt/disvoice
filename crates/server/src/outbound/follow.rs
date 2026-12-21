//! A load from link to final response: target checked, name resolved once
//! and every address checked (F402, F403, F405, blocked domains of F398),
//! then redirects followed by hand, each one checked again in full and
//! counted (F404). The body of a redirect is never read.

use std::net::{IpAddr, SocketAddr};

use hyper::StatusCode;
use hyper::header::LOCATION;

use super::address::VerifiedAddress;
use super::body::Response;
use super::deadline::Deadline;
use super::error::OutboundError;
use super::fetch::{self, Reply};
use super::target::{Target, TargetHost};
use super::{Outbound, Rules};

/// Redirects followed at most; the next one fails the load.
pub const MAX_REDIRECTS: usize = 3;

/// A load whose current target (the link, or a redirect) is checked and
/// resolved, not yet connected.
pub struct Opened<'a> {
    outbound: &'a Outbound,
    rules: &'a Rules,
    deadline: Deadline,
    target: Target,
    addresses: Vec<VerifiedAddress>,
    /// Redirects followed to reach this target.
    redirects: usize,
}

/// What one request of a load gives.
pub enum Step<'a> {
    /// A `200` whose body is left to read.
    Response(Box<Response>),
    /// A redirect, its target checked and resolved in full (F404), not yet
    /// connected: the next step of the same load, under the same deadline.
    Redirect(Opened<'a>),
}

impl<'a> Opened<'a> {
    pub(super) async fn new(
        outbound: &'a Outbound,
        link: &str,
        rules: &'a Rules,
        deadline: Deadline,
    ) -> Result<Self, OutboundError> {
        let target = Target::parse(link).map_err(OutboundError::RefusedTarget)?;
        let addresses = check(outbound, rules, &target, deadline).await?;
        Ok(Self {
            outbound,
            rules,
            deadline,
            target,
            addresses,
            redirects: 0,
        })
    }

    /// Host of the link: its name (lowercase ASCII, no final dot), or its
    /// address.
    pub fn host(&self) -> String {
        match self.target.host() {
            TargetHost::Name(name) => name.clone(),
            TargetHost::Address(address) => address.to_string(),
        }
    }

    /// The checked addresses of the host, tried in this order.
    pub fn addresses(&self) -> &[VerifiedAddress] {
        &self.addresses
    }

    /// Connects, sends the request and follows the redirects, until a
    /// `200` whose body is left to read.
    pub async fn send(self) -> Result<Response, OutboundError> {
        let mut opened = self;
        loop {
            match opened.send_once().await? {
                Step::Response(response) => return Ok(*response),
                Step::Redirect(next) => opened = next,
            }
        }
    }

    /// Connects to the current target and sends its request, once: its
    /// `200`, or its redirect checked and resolved (the fourth one fails
    /// the load), for the caller to decide before connecting again.
    pub async fn send_once(self) -> Result<Step<'a>, OutboundError> {
        let Self {
            outbound,
            rules,
            deadline,
            target,
            addresses,
            redirects,
        } = self;
        let reply = deadline
            .run(fetch::request(outbound, &target, &addresses))
            .await?;
        let status = reply.response.status();
        if status == StatusCode::OK {
            let response = Response::new(reply, target.url().clone(), deadline)?;
            return Ok(Step::Response(Box::new(response)));
        }
        if !is_redirect(status) {
            return Err(OutboundError::Status(status.as_u16()));
        }
        if redirects == MAX_REDIRECTS {
            return Err(OutboundError::Redirects);
        }
        let target = next_target(&target, reply)?;
        let addresses = check(outbound, rules, &target, deadline).await?;
        Ok(Step::Redirect(Self {
            outbound,
            rules,
            deadline,
            target,
            addresses,
            redirects: redirects + 1,
        }))
    }
}

fn is_redirect(status: StatusCode) -> bool {
    matches!(
        status,
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    )
}

/// Target of a redirect, read from `Location` relative to the current one.
/// The reply (and its connection) is dropped unread.
fn next_target(current: &Target, reply: Reply) -> Result<Target, OutboundError> {
    let location = reply
        .response
        .headers()
        .get(LOCATION)
        .and_then(|value| value.to_str().ok())
        .ok_or(OutboundError::Protocol)?;
    let next = current
        .url()
        .join(location)
        .map_err(|_| OutboundError::Protocol)?;
    drop(reply);
    Target::from_url(next).map_err(OutboundError::RefusedTarget)
}

/// Blocked domain, then one resolution, then every address checked: a
/// single refused address refuses the whole name (F403).
async fn check(
    outbound: &Outbound,
    rules: &Rules,
    target: &Target,
    deadline: Deadline,
) -> Result<Vec<VerifiedAddress>, OutboundError> {
    let port = target.port();
    let found: Vec<IpAddr> = match target.host() {
        TargetHost::Address(address) => vec![*address],
        TargetHost::Name(name) => {
            if rules.is_blocked(name) {
                return Err(OutboundError::BlockedDomain);
            }
            deadline
                .run(async {
                    outbound
                        .resolver
                        .resolve(name, port)
                        .await
                        .map_err(|_| OutboundError::Resolution)
                })
                .await?
        }
    };
    if found.is_empty() {
        return Err(OutboundError::Resolution);
    }
    found
        .into_iter()
        .map(|address| {
            VerifiedAddress::check(SocketAddr::new(address, port), rules.own_addresses())
        })
        .collect()
}
