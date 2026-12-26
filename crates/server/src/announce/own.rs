//! The addresses of the server itself, that its own outbound loads must never
//! reach (F405).

use std::net::IpAddr;

use super::Announced;

/// The address the server announces and those it listens on.
#[derive(Clone)]
pub(crate) struct OwnAddresses {
    announced: Announced,
    listening: Vec<IpAddr>,
}

impl OwnAddresses {
    /// Those of a server that announces `announced` and listens on
    /// `listening`; an unspecified address is no address of its own (its
    /// interfaces are private or announced, F405).
    pub(crate) fn new(announced: Announced, listening: [IpAddr; 2]) -> Self {
        let listening = listening.into_iter().filter(|a| !a.is_unspecified());
        Self {
            announced,
            listening: listening.collect(),
        }
    }

    /// The addresses as they are now: the announced one can change.
    pub(crate) fn now(&self) -> Vec<IpAddr> {
        let mut own = self.listening.clone();
        if let Some(announced) = *self.announced.borrow() {
            own.push(announced.ip());
        }
        own
    }
}

#[cfg(test)]
mod tests {
    use std::net::{Ipv4Addr, SocketAddr};

    use super::*;

    /// F405: the announced address follows its changes; "every interface" is
    /// not an address.
    #[test]
    fn the_announced_address_is_the_one_of_the_moment() {
        let ip = |last| IpAddr::V4(Ipv4Addr::new(93, 184, 216, last));
        let (tell, announced) = tokio::sync::watch::channel(None);
        let own = OwnAddresses::new(announced, [ip(1), Ipv4Addr::UNSPECIFIED.into()]);
        assert_eq!(own.now(), [ip(1)]);
        tell.send(Some(SocketAddr::new(ip(2), 7000))).unwrap();
        assert_eq!(own.now(), [ip(1), ip(2)]);
    }
}
