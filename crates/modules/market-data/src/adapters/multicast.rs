//! Exchange multicast on Linux.

use std::collections::HashMap;
use std::io;
use std::net::{SocketAddrV4, UdpSocket};
use std::os::fd::AsRawFd;
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};

use crate::application::ports::{FeedNetwork, PacketSource};
use crate::domain::feed_address::FeedAddress;

/// Room for the burst at the open.
const BUFFER: usize = 16 << 20;
const WAIT: Duration = Duration::from_millis(500);

pub struct Multicast;

struct MulticastSource {
    socket: UdpSocket,
    id: u64,
    granted: usize,
}

impl FeedNetwork for Multicast {
    fn open(&self, a: &FeedAddress) -> io::Result<Box<dyn PacketSource>> {
        let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        s.set_reuse_address(true)?;
        s.set_recv_buffer_size(BUFFER)?;
        // binding to the group and not to every address keeps out other groups that use the same port
        s.bind(&SocketAddrV4::new(a.group, a.port).into())?;
        s.join_multicast_v4(&a.group, &a.card).map_err(|e| explain(e, a))?;
        s.set_read_timeout(Some(WAIT))?;
        // Linux grants less than asked without an error, and reports twice what it granted
        let granted = s.recv_buffer_size()? / 2;
        let socket: UdpSocket = s.into();
        let id = inode(&socket)?;
        Ok(Box::new(MulticastSource { socket, id, granted }))
    }

    fn lost_packets(&self) -> HashMap<u64, u64> {
        std::fs::read_to_string("/proc/net/udp").map(|text| drops(&text)).unwrap_or_default()
    }
}

impl PacketSource for MulticastSource {
    fn receive(&mut self, buffer: &mut [u8]) -> io::Result<Option<usize>> {
        match self.socket.recv(buffer) {
            Ok(n) => Ok(Some(n)),
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            Err(e) => Err(e),
        }
    }

    fn id(&self) -> u64 {
        self.id
    }

    fn buffer_wanted(&self) -> usize {
        BUFFER
    }

    fn buffer_granted(&self) -> usize {
        self.granted
    }
}

fn explain(e: io::Error, a: &FeedAddress) -> io::Error {
    const NO_SUCH_DEVICE: i32 = 19;
    if e.raw_os_error() == Some(NO_SUCH_DEVICE) {
        return io::Error::new(e.kind(), format!("no network card of this server has the address {}", a.card));
    }
    e
}

/// The number under which the kernel lists this socket.
fn inode(socket: &UdpSocket) -> io::Result<u64> {
    let link = std::fs::read_link(format!("/proc/self/fd/{}", socket.as_raw_fd()))?;
    link.to_string_lossy()
        .strip_prefix("socket:[")
        .and_then(|rest| rest.strip_suffix(']'))
        .and_then(|number| number.parse().ok())
        .ok_or_else(|| io::Error::other(format!("unexpected socket link {}", link.display())))
}

/// Dropped packets by inode, from the text of `/proc/net/udp`.
fn drops(text: &str) -> HashMap<u64, u64> {
    const INODE: usize = 9;
    const DROPS: usize = 12;
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let columns: Vec<&str> = line.split_whitespace().collect();
            Some((columns.get(INODE)?.parse().ok()?, columns.get(DROPS)?.parse().ok()?))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn drops_are_read_from_the_kernels_table() {
        let text = "   sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops\n\
                    12345: 0100FCE9:861A 00000000:0000 07 00000000:00000000 00:00000000 00000000 10001        0 98765 2 0000000000000000 42\n";
        assert_eq!(drops(text), HashMap::from([(98765, 42)]));
    }

    #[test]
    fn packets_arrive_only_from_the_joined_group_and_unread_ones_are_counted() {
        let port = 47_311;
        let lo = Ipv4Addr::LOCALHOST;
        let ours = FeedAddress { group: Ipv4Addr::new(233, 252, 0, 11), port, card: lo };
        let other = FeedAddress { group: Ipv4Addr::new(233, 252, 0, 12), ..ours };
        let mut source = Multicast.open(&ours).unwrap();
        let _other = Multicast.open(&other).unwrap();

        let sender = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).unwrap();
        sender.set_multicast_if_v4(&lo).unwrap();
        let send = |to: &FeedAddress, text: &[u8]| {
            sender.send_to(text, &SocketAddrV4::new(to.group, port).into()).unwrap();
        };
        send(&other, b"not for us");
        send(&ours, b"for us");
        let mut buffer = [0u8; 64];
        let n = source.receive(&mut buffer).unwrap().expect("a packet");
        assert_eq!(&buffer[..n], b"for us");
        assert_eq!(source.receive(&mut buffer).unwrap(), None);
        assert_eq!(Multicast.lost_packets().get(&source.id()), Some(&0));
    }

    #[test]
    fn a_card_this_server_does_not_have_is_named() {
        let a = FeedAddress { group: Ipv4Addr::new(233, 252, 0, 13), port: 47_312, card: Ipv4Addr::new(192, 0, 2, 77) };
        let e = Multicast.open(&a).err().expect("no such card");
        assert!(e.to_string().contains("192.0.2.77"), "{e}");
    }
}
