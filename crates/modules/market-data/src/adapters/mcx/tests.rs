//! Packets and their list of messages are made up here, with the names that MCX uses.

use rust_decimal::dec;

use super::*;

const LIST: &str = r#"<templates>
  <template name="MDPacketHeader" id="65"><uInt32 name="PacketSeqNum"/></template>
  <template name="DepthIncremental" id="102">
    <uInt32 name="MsgSeqNum"><increment/></uInt32>
    <string name="Sender" presence="optional"><copy/></string>
    <sequence name="MDIncGrp"><length name="NoMDEntries"/>
      <uInt32 name="MDUpdateAction"><copy value="1"/></uInt32>
      <uInt32 name="MDEntryType"><copy/></uInt32>
      <int64 name="SecurityID"><copy/></int64>
      <decimal name="MDEntryPx" presence="optional"><delta/></decimal>
      <uInt32 name="NumberOfOrders" presence="optional"><delta/></uInt32>
      <int64 name="MDEntryTime" presence="optional"><copy/></int64>
      <group name="TradeEntryGrp" presence="optional">
        <uInt32 name="TradeCondition" presence="optional"><default value="1"/></uInt32>
        <uInt32 name="Venue"><constant value="4"/></uInt32>
      </group>
    </sequence>
  </template>
  <template name="DepthSnapshot" id="101">
    <int64 name="SecurityID"/>
    <byteVector name="Raw" presence="optional"/>
    <sequence name="MDSshGrp"><length name="NoMDEntries"/>
      <uInt32 name="MDEntryType"/>
      <uInt32 name="TradeCondition" presence="optional"/>
      <decimal name="MDEntryPx" presence="optional"/>
      <int64 name="MDEntryTime" presence="optional"/>
    </sequence>
  </template>
</templates>"#;

const GOLD: i64 = 4_711;
/// In billionths of a second since 1970.
const TEN_O_CLOCK: i64 = 1_798_518_600_000_000_000;

/// The numbers of a message, packed.
#[derive(Default)]
struct Packed(Vec<u8>);

impl Packed {
    fn bits(mut self, bits: &[u8]) -> Self {
        for (n, seven) in bits.chunks(7).enumerate() {
            let byte = (0..7).fold(0, |all, at| all << 1 | seven.get(at).copied().unwrap_or(0));
            let is_last = (n + 1) * 7 >= bits.len();
            self.0.push(byte | if is_last { 128 } else { 0 });
        }
        self
    }

    fn number(mut self, number: i64) -> Self {
        let mut parts = vec![(number & 127) as u8 | 128];
        let mut rest = number >> 7;
        // the first byte also carries the sign
        while !(rest == 0 && parts.last().unwrap() & 64 == 0 || rest == -1 && parts.last().unwrap() & 64 != 0) {
            parts.push((rest & 127) as u8);
            rest >>= 7;
        }
        self.0.extend(parts.iter().rev());
        self
    }

    /// For fields that can be missing.
    fn some(self, number: i64) -> Self {
        self.number(if number >= 0 { number + 1 } else { number })
    }

    fn missing(self) -> Self {
        self.number(0)
    }
}

fn header() -> Vec<u8> {
    let header = Packed::default().bits(&[1]).number(65).number(9).0;
    [header, Packed::default().bits(&[1]).number(120).0].concat()
}

/// A trade of gold at 140012.5, then a bid one point lower.
fn live(action: i64, which: Option<i64>) -> Vec<u8> {
    let message = Packed::default().bits(&[1, 1, 0]).number(102).number(5).number(2);
    let trade = message.bits(&[1, 1, 1, 1, 1]).number(action).number(2).number(GOLD);
    let trade = trade.some(-1).number(1_400_125).missing().some(TEN_O_CLOCK);
    let trade = match which {
        Some(which) => trade.bits(&[1]).some(which),
        None => trade.bits(&[0]),
    };
    trade.bits(&[0, 1, 0, 0, 0]).number(0).some(0).number(-10).some(3).0
}

fn snapshot(prices: &[(i64, Option<i64>, i64)]) -> Vec<u8> {
    let message = Packed::default().bits(&[1]).number(101).number(GOLD);
    let mut out = message.some(2).0;
    out.extend([200, 1]);
    let mut out = Packed(out).number(prices.len() as i64);
    for (kind, which, price) in prices {
        out = out.number(*kind);
        out = which.map_or_else(|| Packed(out.0.clone()).missing(), |which| Packed(out.0.clone()).some(which));
        out = out.some(-2).number(*price).some(TEN_O_CLOCK);
    }
    out.0
}

fn read(packet: &[u8]) -> Reading {
    let mut out = Reading::default();
    McxReader::new(Templates::read(LIST).unwrap()).read(packet, &mut out);
    out
}

fn gold(price: Decimal) -> News {
    News::Trade { token: GOLD, price, mark: Mark::Time(TEN_O_CLOCK) }
}

#[test]
fn a_trade_is_read_and_bids_are_not() {
    let out = read(&[header(), live(0, None), live(0, Some(3))].concat());
    assert_eq!((out.news, out.unreadable, out.unused), (vec![gold(dec!(140012.5)), gold(dec!(140012.5))], 0, 1));
}

#[test]
fn a_cancelled_trade_or_another_price_is_not_the_last_trade() {
    assert!(read(&live(2, None)).news.is_empty());
    assert!(read(&live(0, Some(2 + 8))).news.is_empty(), "opening and lowest price");
}

/// Yesterday's close comes last in it. Taken for a trade, it would put the profit of the day back to zero.
#[test]
fn a_snapshot_has_many_prices_and_one_of_them_is_the_last_trade() {
    let prices = [
        (0, None, 1),
        (2, Some(1 + 4), 14_001_300),
        (2, Some(8), 13_900_000),
        (2, Some(128), 13_950_000),
        (2, None, 5),
    ];
    assert_eq!(read(&snapshot(&prices)).news, [gold(dec!(140013))]);
}

#[test]
fn numbers_of_every_size_and_sign_are_read() {
    for price in [0, 1, 63, 64, -1, -64, -65, 8191, 8192, -8193, i64::from(i32::MAX), i64::MIN / 1000] {
        assert_eq!(read(&snapshot(&[(2, Some(1), price)])).news, [gold(Decimal::new(price, 2))]);
    }
}

#[test]
fn an_unknown_kind_of_message_ends_the_packet_and_is_counted() {
    let unknown = Packed::default().bits(&[1]).number(99).0;
    let out = read(&[live(0, None), unknown, live(0, None)].concat());
    assert_eq!((out.news.len(), out.unreadable), (1, 1));
}

#[test]
fn no_packet_can_stop_the_program() {
    let good = [header(), live(0, Some(1)), snapshot(&[(2, Some(1), 5)])].concat();
    for length in 0..good.len() {
        read(&good[..length]);
        for damage in [0, 127, 128, 255] {
            let mut damaged = good.clone();
            damaged[length] = damage;
            read(&damaged);
        }
    }
}

#[test]
fn a_very_long_number_is_damage() {
    let endless = [&[192][..], &[127; 40], &[255]].concat();
    assert_eq!(read(&endless).unreadable, 1);
}
