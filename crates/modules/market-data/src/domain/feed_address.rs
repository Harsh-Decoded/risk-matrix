use std::fmt;
use std::net::Ipv4Addr;
use std::str::FromStr;

/// Where one segment's prices arrive, written `group:port@card`, for example `233.252.0.1:34330@192.0.2.10`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeedAddress {
    pub group: Ipv4Addr,
    pub port: u16,
    /// Address of this server's network card that the exchange line is on.
    pub card: Ipv4Addr,
}

#[derive(Debug, PartialEq, thiserror::Error)]
pub enum AddressError {
    #[error("write it as group:port@card, for example 233.252.0.1:34330@192.0.2.10")]
    Shape,
    #[error("{0} is not a multicast address (224.0.0.0 to 239.255.255.255)")]
    NotMulticast(Ipv4Addr),
    #[error("name the network card by its own address; {0} would let the system pick one")]
    AnyCard(Ipv4Addr),
}

impl FromStr for FeedAddress {
    type Err = AddressError;

    fn from_str(text: &str) -> Result<Self, AddressError> {
        let (target, card) = text.trim().split_once('@').ok_or(AddressError::Shape)?;
        let (group, port) = target.split_once(':').ok_or(AddressError::Shape)?;
        let group: Ipv4Addr = group.parse().map_err(|_| AddressError::Shape)?;
        let port: u16 = port.parse().map_err(|_| AddressError::Shape)?;
        let card: Ipv4Addr = card.parse().map_err(|_| AddressError::Shape)?;
        if port == 0 {
            return Err(AddressError::Shape);
        }
        if !group.is_multicast() {
            return Err(AddressError::NotMulticast(group));
        }
        if card.is_unspecified() || card.is_multicast() || card.is_broadcast() {
            return Err(AddressError::AnyCard(card));
        }
        Ok(Self { group, port, card })
    }
}

impl fmt::Display for FeedAddress {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}@{}", self.group, self.port, self.card)
    }
}

#[cfg(test)]
impl FeedAddress {
    pub(crate) fn sample() -> Self {
        Self { group: Ipv4Addr::new(233, 252, 0, 1), port: 1, card: Ipv4Addr::LOCALHOST }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_address_reads_back() {
        let text = "233.252.0.1:34330@192.0.2.10";
        assert_eq!(text.parse::<FeedAddress>().unwrap().to_string(), text);
    }

    #[test]
    fn nothing_is_guessed() {
        let read = |t: &str| t.parse::<FeedAddress>().unwrap_err();
        assert_eq!(read("233.252.0.1:34330"), AddressError::Shape);
        assert_eq!(read("233.252.0.1:0@192.0.2.10"), AddressError::Shape);
        assert_eq!(read("233.252.0.1:34330@eth0"), AddressError::Shape);
        assert_eq!(read("192.0.2.1:34330@192.0.2.10"), AddressError::NotMulticast(Ipv4Addr::new(192, 0, 2, 1)));
        assert_eq!(read("233.252.0.1:34330@0.0.0.0"), AddressError::AnyCard(Ipv4Addr::UNSPECIFIED));
    }
}
