//! What a notification opens when clicked (F346): the server, by its
//! address (the only name of a server that outlives a launch), and the
//! place. The system carries it as a text key and gives it back with the
//! click.

use disvoice_protocol::ChannelId;

/// Separates the place from the address in a key: an address never holds
/// it.
const SEPARATOR: char = ' ';

/// The server and the place of a notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Target {
    /// Address of the server, as in `servers.json`.
    pub(crate) address: String,
    /// Channel or conversation of the message.
    pub(crate) place: ChannelId,
}

impl Target {
    /// The key given to the system.
    pub(crate) fn key(&self) -> String {
        format!("{}{SEPARATOR}{}", self.place.get(), self.address)
    }

    /// The target of a key given back by the system; `None` for a key
    /// that is not one of ours.
    pub(crate) fn of_key(key: &str) -> Option<Self> {
        let (place, address) = key.split_once(SEPARATOR)?;
        let place = ChannelId::new(place.parse().ok()?).ok()?;
        (!address.is_empty()).then(|| Self {
            address: address.to_owned(),
            place,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F346: the key comes back to the same server and place, an IPv6
    /// address with its port included.
    #[test]
    fn a_key_gives_back_its_target() {
        for address in ["voice.example:7000", "[::1]:7000", "10.0.0.2:443"] {
            let target = Target {
                address: address.to_owned(),
                place: ChannelId::new(42).unwrap_or_else(|error| panic!("{error}")),
            };
            assert_eq!(Target::of_key(&target.key()), Some(target));
        }
    }

    /// A key that is not ours opens nothing.
    #[test]
    fn a_foreign_key_opens_nothing() {
        for key in ["", "42", "x a.example:1", "0 a.example:1", "42 "] {
            assert_eq!(Target::of_key(key), None, "{key}");
        }
    }
}
