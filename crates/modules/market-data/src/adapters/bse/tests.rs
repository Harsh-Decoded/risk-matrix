//! Packets are made up here in BSE's layout.

use rust_decimal::dec;

use super::*;

/// Builds the market of a contract field by field.
struct Market {
    segment: Segment,
    number: u64,
    /// Writes every number whole, even where a difference would do.
    whole: bool,
    bids: usize,
    offers: usize,
}

const SHARE: Market = Market { segment: Segment::BseCash, number: 500_325, whole: false, bids: 5, offers: 5 };

impl Market {
    fn field(&self, out: &mut Vec<u8>, bytes: usize) {
        if self.whole {
            out.extend(WHOLE.to_be_bytes());
            out.extend(&[0, 0, 0, 0, 0, 0, 1, 0][8 - bytes..]);
        } else {
            out.extend([0xff, 0xf0]);
        }
    }

    fn message(&self, long_number: bool) -> Vec<u8> {
        let mut m = if long_number { self.number.to_be_bytes().to_vec() } else { vec![] };
        if !long_number {
            m.extend((self.number as u32).to_be_bytes());
        }
        m.extend(7u32.to_be_bytes());
        m.extend(3_000u64.to_be_bytes());
        m.extend(4_500_000u64.to_be_bytes());
        m.extend([0; 28]);
        m.extend(1_798_518_600_000_000_000u64.to_be_bytes());
        m.extend(0u32.to_be_bytes());
        m.extend(25u64.to_be_bytes());
        m.extend(150_005u32.to_be_bytes());
        for bytes in [4, 4, 4, 4, 4, 4, 8, 8, 8, 4, 4, 4, 4, 8] {
            self.field(&mut m, bytes);
        }
        m.extend([9, 9]);
        self.field(&mut m, 8);
        m.extend([9, 9]);
        for bytes in [8, 4, 8, 4] {
            self.field(&mut m, bytes);
        }
        let last = if self.segment == Segment::BseCash { 8 } else { 4 };
        for (levels, end) in [(self.bids, END_OF_BIDS), (self.offers, END_OF_OFFERS)] {
            for bytes in [4, 8, 4, 8, last].repeat(levels) {
                self.field(&mut m, bytes);
            }
            if levels < LEVELS {
                m.extend(end.to_be_bytes());
            }
        }
        m
    }
}

fn packet(kind: u32, messages: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0; HEADER];
    out[..4].copy_from_slice(&kind.to_be_bytes());
    out[COUNT..].copy_from_slice(&(messages.len() as u16).to_be_bytes());
    out.extend(messages.concat());
    out
}

fn read(segment: Segment, packet: &[u8]) -> Reading {
    let mut out = Reading::default();
    BseReader::new(segment).read(packet, &mut out);
    out
}

fn trade(token: i64) -> News {
    News::Trade { token, price: dec!(1500.05), mark: Mark::Quantity(3_000) }
}

#[test]
fn every_message_of_a_packet_is_read_whatever_its_length() {
    for segment in [Segment::BseCash, Segment::BseFo] {
        let markets = [
            Market { segment, ..SHARE },
            Market { segment, number: 2, bids: 0, offers: 2, ..SHARE },
            Market { segment, number: 3, whole: true, bids: 3, offers: 0 },
            Market { segment, number: 4, whole: true, ..SHARE },
        ];
        let out = read(segment, &packet(2020, &markets.map(|m| m.message(false))));
        assert_eq!((out.news, out.unreadable), (vec![trade(500_325), trade(2), trade(3), trade(4)], 0));
    }
}

#[test]
fn long_numbers_of_contracts_exist_for_cash_only() {
    let packet = packet(2021, &[Market { number: 5_000_000_000, ..SHARE }.message(true)]);
    assert_eq!(read(Segment::BseCash, &packet).news, [trade(5_000_000_000)]);
    let fo = read(Segment::BseFo, &packet);
    assert_eq!((fo.news.len(), fo.unused), (0, 1));
}

#[test]
fn indices_are_told_by_the_symbol_of_their_options() {
    let index = |name: &str, value: u32| {
        let mut m = vec![0; 20];
        m.extend(value.to_be_bytes());
        m.extend(format!("{name:<7}").as_bytes());
        m.extend([0; 9]);
        m
    };
    let packet = packet(2011, &[index("SENSEX", 7_512_345), index("BSE100", 1), index("SNSX50", 2_400_000)]);
    let expected = [("SENSEX", dec!(75123.45)), ("SENSEX50", dec!(24000))]
        .map(|(symbol, value)| News::Index { symbol: symbol.into(), value });
    assert_eq!(read(Segment::BseCash, &packet).news, expected);
}

#[test]
fn a_damaged_message_ends_the_packet_and_is_counted() {
    let mut bytes = packet(2020, &[SHARE.message(false), SHARE.message(false)]);
    bytes.truncate(bytes.len() - 3);
    let out = read(Segment::BseCash, &bytes);
    assert_eq!((out.news.len(), out.unreadable), (1, 1));
    assert_eq!(read(Segment::BseCash, b"test").unreadable, 1);
}

#[test]
fn no_packet_can_stop_the_program() {
    let good = packet(2020, &[SHARE.message(false), Market { whole: true, ..SHARE }.message(false)]);
    for length in 0..good.len() {
        read(Segment::BseCash, &good[..length]);
        for damage in [0, 127, 255] {
            let mut damaged = good.clone();
            damaged[length] = damage;
            read(Segment::BseCash, &damaged);
            read(Segment::BseFo, &damaged);
        }
    }
}
