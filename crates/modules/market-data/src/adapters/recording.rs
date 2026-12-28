//! Recordings of exchange lines in the pcap format, which tcpdump writes and Wireshark can write.

use std::fs::File;
use std::io::{self, BufReader, ErrorKind, Read};
use std::path::Path;

use jiff::Timestamp;

use crate::application::checking::{Packet, Recording};

/// No device records more of one packet.
const LARGEST_RECORD: usize = 262_144;
const IPV4: u16 = 0x0800;
const VLAN: [u16; 2] = [0x8100, 0x88a8];
const UDP: u8 = 17;

#[derive(Clone, Copy)]
enum Link {
    Ethernet,
    /// The packets start with the IP header.
    Ip,
    /// tcpdump on all network cards at once writes one of these two.
    AnyCard,
    AnyCardNew,
}

pub struct PcapFile {
    file: Box<dyn Read>,
    high_byte_first: bool,
    /// How many nanoseconds one unit of the second part of a time has.
    unit: u32,
    link: Link,
    skipped: u64,
    /// Read already, to know when the recording starts.
    first: Option<Packet>,
}

impl PcapFile {
    /// `Err` holds the reason in words.
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|e| e.to_string())?;
        Self::new(Box::new(BufReader::with_capacity(1 << 20, file)))
    }

    fn new(mut file: Box<dyn Read>) -> Result<Self, String> {
        let mut start = [0u8; 24];
        file.read_exact(&mut start).map_err(|_| "it is not a recording: it is too short")?;
        let (high_byte_first, unit) = match start[..4] {
            [0xd4, 0xc3, 0xb2, 0xa1] => (false, 1000),
            [0xa1, 0xb2, 0xc3, 0xd4] => (true, 1000),
            [0x4d, 0x3c, 0xb2, 0xa1] => (false, 1),
            [0xa1, 0xb2, 0x3c, 0x4d] => (true, 1),
            [0x0a, 0x0d, 0x0d, 0x0a] => return Err("it is a pcapng file: save it as pcap in Wireshark".into()),
            _ => return Err("it is not a pcap file".into()),
        };
        let mut out = Self { file, high_byte_first, unit, link: Link::Ip, skipped: 0, first: None };
        out.link = match out.number(&start[20..]) & 0xffff {
            1 => Link::Ethernet,
            101 | 228 => Link::Ip,
            113 => Link::AnyCard,
            276 => Link::AnyCardNew,
            other => return Err(format!("it was recorded on a network of an unknown kind ({other})")),
        };
        Ok(out)
    }

    /// When its first packet came in. `Err` holds the reason in words.
    pub fn started(&mut self) -> Result<Timestamp, String> {
        if self.first.is_none() {
            self.first = self.next().map_err(|e| e.to_string())?;
        }
        self.first.as_ref().map(|packet| packet.at).ok_or_else(|| "it has no packets".into())
    }

    fn number(&self, bytes: &[u8]) -> u32 {
        let bytes = [bytes[0], bytes[1], bytes[2], bytes[3]];
        if self.high_byte_first { u32::from_be_bytes(bytes) } else { u32::from_le_bytes(bytes) }
    }
}

impl Recording for PcapFile {
    fn next(&mut self) -> io::Result<Option<Packet>> {
        if let Some(first) = self.first.take() {
            return Ok(Some(first));
        }
        loop {
            let mut head = [0u8; 16];
            match self.file.read(&mut head[..1])? {
                0 => return Ok(None),
                _ => self.file.read_exact(&mut head[1..])?,
            }
            let length = self.number(&head[8..]) as usize;
            if length > LARGEST_RECORD {
                return Err(io::Error::new(ErrorKind::InvalidData, "it is damaged"));
            }
            let mut frame = vec![0u8; length];
            self.file.read_exact(&mut frame)?;
            let nanoseconds = i128::from(self.number(&head)) * 1_000_000_000
                + i128::from(self.number(&head[4..])) * i128::from(self.unit);
            let at = Timestamp::from_nanosecond(nanoseconds).map_err(io::Error::other)?;
            match content(&frame, self.link) {
                Some(content) => return Ok(Some(Packet { at, content: content.to_vec() })),
                None => self.skipped += 1,
            }
        }
    }

    fn skipped(&self) -> u64 {
        self.skipped
    }
}

/// What the exchange sent. `None` for anything that is not a whole UDP packet.
fn content(frame: &[u8], link: Link) -> Option<&[u8]> {
    let u16_at = |bytes: &[u8], at: usize| Some(u16::from_be_bytes([*bytes.get(at)?, *bytes.get(at + 1)?]));
    let ip = match link {
        Link::Ip => frame,
        Link::Ethernet => {
            let mut at = 12;
            while VLAN.contains(&u16_at(frame, at)?) {
                at += 4;
            }
            frame.get(at + 2..).filter(|_| u16_at(frame, at) == Some(IPV4))?
        }
        Link::AnyCard => frame.get(16..).filter(|_| u16_at(frame, 14) == Some(IPV4))?,
        Link::AnyCardNew => frame.get(20..).filter(|_| u16_at(frame, 0) == Some(IPV4))?,
    };
    let is_part_of_one = u16_at(ip, 6)? & 0x3fff != 0;
    if ip[0] >> 4 != 4 || *ip.get(9)? != UDP || is_part_of_one {
        return None;
    }
    let udp = ip.get(usize::from(ip[0] & 15) * 4..)?;
    udp.get(8..u16_at(udp, 4)?.into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip_packet(content: &[u8]) -> Vec<u8> {
        let mut out = vec![0x45, 0, 0, 0, 0, 0, 0x40, 0, 64, UDP, 0, 0, 192, 0, 2, 1, 233, 252, 0, 1];
        out.extend([0x9c, 0x40, 0x9c, 0x41, 0, 8 + content.len() as u8, 0, 0]);
        out.extend(content);
        out
    }

    fn file(link: u8, frames: &[Vec<u8>]) -> Vec<u8> {
        let mut out = vec![0xd4, 0xc3, 0xb2, 0xa1, 2, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, link, 0, 0, 0];
        for frame in frames {
            out.extend(1_798_518_600u32.to_le_bytes());
            out.extend(250_000u32.to_le_bytes());
            out.extend([(frame.len() as u32).to_le_bytes(), (frame.len() as u32).to_le_bytes()].concat());
            out.extend(frame);
        }
        out
    }

    fn read(file: Vec<u8>) -> (Vec<Vec<u8>>, u64, bool) {
        let mut recording = PcapFile::new(Box::new(io::Cursor::new(file))).unwrap();
        let _ = recording.started();
        let mut out = Vec::new();
        loop {
            match recording.next() {
                Ok(Some(packet)) => {
                    assert_eq!(packet.at.to_string(), "2026-12-29T04:30:00.25Z");
                    out.push(packet.content);
                }
                end => return (out, recording.skipped(), end.is_ok()),
            }
        }
    }

    #[test]
    fn packets_are_found_on_every_kind_of_network() {
        let ip = ip_packet(b"price");
        let ethernet = [&[0u8; 12][..], &[8, 0], &ip].concat();
        let vlan = [&[0u8; 12][..], &[0x81, 0, 0, 5, 8, 0], &ip].concat();
        let any_card = [&[0u8; 14][..], &[8, 0], &ip].concat();
        let any_card_new = [&[8, 0][..], &[0; 18], &ip].concat();
        for (link, frame) in [(1, ethernet), (1, vlan), (101, ip.clone()), (228, ip), (113, any_card)] {
            assert_eq!(read(file(link, &[frame])), (vec![b"price".to_vec()], 0, true), "{link}");
        }
        assert_eq!(content(&any_card_new, Link::AnyCardNew), Some(&b"price"[..]));
    }

    #[test]
    fn whatever_is_no_price_packet_is_counted_and_left_out() {
        let mut tcp = ip_packet(b"x");
        tcp[9] = 6;
        let mut part = ip_packet(b"x");
        part[7] = 1;
        assert_eq!(read(file(101, &[tcp, ip_packet(b"price"), part, vec![]])).1, 3);
    }

    #[test]
    fn a_recording_that_was_cut_off_gives_what_it_has() {
        let whole = file(101, &[ip_packet(b"one"), ip_packet(b"two")]);
        assert_eq!(read(whole[..whole.len() - 1].to_vec()), (vec![b"one".to_vec()], 0, false));
    }

    #[test]
    fn other_files_are_refused_with_a_reason() {
        let reason = |file: Vec<u8>| PcapFile::new(Box::new(io::Cursor::new(file))).err().unwrap();
        assert!(reason(vec![0; 24]).contains("not a pcap file"));
        assert!(reason(vec![1]).contains("too short"));
        assert!(reason([&[0x0a, 0x0d, 0x0d, 0x0a][..], &[0; 20]].concat()).contains("save it as pcap"));
        assert!(reason(file(9, &[])).contains("unknown kind (9)"));
        assert!(PcapFile::open(Path::new("/nowhere")).is_err());
    }
}
