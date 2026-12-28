//! NSE's broadcast for cash, F&O and currency.
//!
//! A packet holds several blocks, each packed or not, and each block holds one or more messages. Whatever is damaged is
//! skipped alone, as long as its length is known.

mod lzo;
mod messages;

use crate::adapters::bytes::u16_at;
use crate::application::ports::PacketReader;
use crate::domain::news::Reading;

pub use messages::Prices;

/// Bytes that every message starts with, before the header that its length counts from.
const PREFIX: usize = 8;
const HEADER: usize = 40;
const CODE: usize = PREFIX + 10;
const LENGTH: usize = PREFIX + 38;
/// The message with the open interest of the whole market fills its packet, and its length can be larger than what is
/// left. Nothing follows it.
const FILLS_THE_PACKET: u16 = 17130;

pub struct NseReader {
    prices: Prices,
    unpacked: Vec<u8>,
}

impl NseReader {
    pub fn new(prices: Prices) -> Self {
        Self { prices, unpacked: Vec::new() }
    }
}

impl PacketReader for NseReader {
    fn read(&mut self, packet: &[u8], out: &mut Reading) {
        let Some(blocks) = u16_at(packet, 2) else {
            out.unreadable += 1;
            return;
        };
        let mut at = 4;
        for _ in 0..blocks {
            let Some(packed) = u16_at(packet, at).map(usize::from) else {
                out.unreadable += 1;
                return;
            };
            at += 2;
            if packed == 0 {
                // one message, not packed
                match messages(&packet[at..], 1, self.prices, out) {
                    Some(length) => at += length,
                    None => return,
                }
                continue;
            }
            let Some(block) = packet.get(at..at + packed) else {
                out.unreadable += 1;
                return;
            };
            at += packed;
            if lzo::unpack(block, &mut self.unpacked).is_ok() {
                messages(&self.unpacked, usize::MAX, self.prices, out);
            } else {
                out.unreadable += 1;
            }
        }
    }
}

/// Reads up to `most` messages that stand one after the other, and gives their length together. `None` when the length
/// of one is not known, so that nothing after it can be found.
fn messages(bytes: &[u8], most: usize, prices: Prices, out: &mut Reading) -> Option<usize> {
    let mut at = 0;
    for _ in 0..most {
        let rest = &bytes[at..];
        if rest.is_empty() && most > 1 {
            break;
        }
        let (Some(code), Some(length)) = (u16_at(rest, CODE), u16_at(rest, LENGTH)) else {
            out.unreadable += 1;
            return None;
        };
        let length = PREFIX + usize::from(length);
        if code == FILLS_THE_PACKET && length > rest.len() {
            out.unused += 1;
            return None;
        }
        let Some(message) = rest.get(..length).filter(|m| m.len() >= PREFIX + HEADER) else {
            out.unreadable += 1;
            return None;
        };
        if prices.read(code, &message[PREFIX + HEADER..], out).is_none() {
            out.unreadable += 1;
        }
        at += length;
    }
    Some(at)
}

#[cfg(test)]
mod tests;
