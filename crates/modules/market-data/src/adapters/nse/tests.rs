//! Packets are made up here in the layout that NSE describes.

use jiff::civil::date;
use reference::{Identity, Side};
use rust_decimal::{Decimal, dec};

use super::*;
use crate::domain::news::{ContractName, Mark, News};

/// 29 December 2026, 10:00 in India, as NSE counts.
const TEN_O_CLOCK: i32 = 1_483_005_600;

fn message(code: u16, body: &[u8]) -> Vec<u8> {
    let mut out = vec![0; PREFIX + HEADER];
    out[CODE..CODE + 2].copy_from_slice(&code.to_be_bytes());
    out[LENGTH..LENGTH + 2].copy_from_slice(&((HEADER + body.len()) as u16).to_be_bytes());
    out.extend(body);
    out
}

/// Each message in a block of its own, not packed.
fn packet(messages: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![2, 0];
    out.extend((messages.len() as u16).to_be_bytes());
    for m in messages {
        out.extend([0, 0]);
        out.extend(m);
    }
    out
}

/// All messages in one packed block of copied bytes only.
fn packed(messages: &[Vec<u8>]) -> Vec<u8> {
    let bytes = messages.concat();
    let more = bytes.len() - 3 - 15;
    let mut block = vec![0; 1 + (more - 1) / 255];
    block.push(((more - 1) % 255 + 1) as u8);
    block.extend(&bytes);
    block.extend([0x11, 0, 0]);
    let mut out = vec![2, 0, 0, 1];
    out.extend((block.len() as u16).to_be_bytes());
    out.extend(block);
    out
}

/// Zeros with numbers at the places given.
fn fields(length: usize, numbers: &[(usize, i32)]) -> Vec<u8> {
    let mut out = vec![0; length];
    for (at, number) in numbers {
        out[*at..at + 4].copy_from_slice(&number.to_be_bytes());
    }
    out
}

fn with_text(mut bytes: Vec<u8>, texts: &[(usize, &str)]) -> Vec<u8> {
    for (at, text) in texts {
        bytes[*at..at + text.len()].copy_from_slice(text.as_bytes());
    }
    bytes
}

fn narrow(token: i32, last: i32) -> Vec<u8> {
    fields(214, &[(0, token), (8, 500), (12, last), (26, TEN_O_CLOCK)])
}

fn wide(token: i32, last: i32) -> Vec<u8> {
    fields(258, &[(0, token), (12, 500), (16, last), (30, TEN_O_CLOCK)])
}

fn counted(contracts: &[Vec<u8>]) -> Vec<u8> {
    [(contracts.len() as u16).to_be_bytes().to_vec(), contracts.concat()].concat()
}

fn day(contracts: &[Vec<u8>], filled_up: usize) -> Vec<u8> {
    [vec![0, 0], counted(contracts), vec![0; filled_up]].concat()
}

fn read(prices: Prices, packet: &[u8]) -> Reading {
    let mut out = Reading::default();
    NseReader::new(prices).read(packet, &mut out);
    out
}

fn news(prices: Prices, packet: &[u8]) -> Vec<News> {
    let out = read(prices, packet);
    assert_eq!((out.unreadable, out.unused), (0, 0));
    out.news
}

fn trade(token: i64, price: Decimal) -> News {
    let at = kernel::ist::at(date(2026, 12, 29), 10, 0).as_second();
    News::Trade { token, price, mark: Mark::Time(at * 1_000_000_000) }
}

#[test]
fn a_message_with_one_or_two_contracts_is_read() {
    let both = packet(&[message(7208, &counted(&[narrow(35001, 2_412_005), narrow(35002, 380)]))]);
    assert_eq!(news(Prices::Fo, &both), [trade(35001, dec!(24120.05)), trade(35002, dec!(3.80))]);
    let one_with_room = [counted(&[narrow(35001, 380)]), vec![0; 214]].concat();
    assert_eq!(news(Prices::Fo, &packet(&[message(7208, &one_with_room)])), [trade(35001, dec!(3.80))]);
    let one = packet(&[message(17208, &counted(&[wide(35001, 380)]))]);
    assert_eq!(news(Prices::Fo, &one), [trade(35001, dec!(3.80))]);
}

#[test]
fn cash_writes_wide_contracts_in_all_its_messages() {
    let depth = packet(&[
        message(7208, &counted(&[wide(2885, 150_000), wide(0, 0)])),
        message(18705, &counted(&[wide(2885, 150_010)])),
    ]);
    assert_eq!(news(Prices::Cash, &depth), [trade(2885, dec!(1500)), trade(2885, dec!(1500.10))]);
}

#[test]
fn an_auction_shows_the_last_trade() {
    let share = fields(248, &[(0, 2885), (24, 150_000), (38, TEN_O_CLOCK)]);
    let auction = packet(&[message(18710, &counted(&[share, vec![0; 248]]))]);
    assert_eq!(news(Prices::Cash, &auction), [trade(2885, dec!(1500))]);
}

#[test]
fn currency_prices_have_seven_decimals() {
    let rupee = packet(&[message(7208, &counted(&[narrow(1001, 902_525_000)]))]);
    assert_eq!(news(Prices::Currency, &rupee), [trade(1001, dec!(90.2525))]);
}

#[test]
fn the_official_close_of_the_day_names_its_contract() {
    let expiry = (date(2027, 1, 5) - date(1980, 1, 1)).get_days() * 86_400 + 52_200;
    let option = |length| {
        let numbers = fields(length, &[(16, expiry), (20, 2_400_000), (42, 21_035)]);
        with_text(numbers, &[(0, "OPTIDX"), (6, "NIFTY     "), (24, "CE")])
    };
    let future = with_text(fields(86, &[(16, expiry), (20, -1), (42, 2_412_000)]), &[(6, "NIFTY"), (24, "XX")]);
    let identity =
        Identity::Option { symbol: "NIFTY".into(), expiry: date(2027, 1, 5), strike: dec!(24000), side: Side::Call };
    let close = |identity, price| News::Close { contract: ContractName::Identity(identity), price };
    for (length, filled_up) in [(86, 0), (82, 0), (74, 0), (86, 6), (86, 3 * 86)] {
        let body = day(&[option(length)], filled_up);
        let read = news(Prices::Fo, &packet(&[message(1833, &body)]));
        assert_eq!(read, [close(identity.clone(), dec!(210.35))], "{length} bytes and {filled_up} more");
    }
    let of_future = Identity::Future { symbol: "NIFTY".into(), expiry: date(2027, 1, 5) };
    let read = news(Prices::Fo, &packet(&[message(11833, &day(&[future], 0))]));
    assert_eq!(read, [close(of_future, dec!(24120))]);

    let share = |market: i32| with_text(fields(62, &[(10, market), (26, 149_850)]), &[(0, "RELIANCE  "), (10, "EQ")]);
    let read = news(Prices::Cash, &packet(&[message(18201, &day(&[share(1), share(2)], 0))]));
    let of_share = Identity::Cash { symbol: "RELIANCE".into(), series: Some("EQ".into()) };
    assert_eq!(read, [close(of_share, dec!(1498.50))], "the close of the odd lots is left out");
}

#[test]
fn indices_are_told_by_the_symbol_of_their_options() {
    let index = |name: &str, value| with_text(fields(72, &[(22, value)]), &[(0, name)]);
    let body = counted(&[index("Nifty Bank", 5_468_695), index("Nifty Smallcap 50", 1), index("Nifty 50", 2_305_310)]);
    let expected = [("BANKNIFTY", dec!(54686.95)), ("NIFTY", dec!(23053.10))]
        .map(|(symbol, value)| News::Index { symbol: symbol.into(), value });
    assert_eq!(news(Prices::Cash, &packet(&[message(7207, &body)])), expected);
}

#[test]
fn packed_blocks_hold_several_messages() {
    let messages = [message(17208, &counted(&[wide(1, 100), wide(2, 200)])), message(17208, &counted(&[wide(3, 300)]))];
    let expected = [trade(1, dec!(1)), trade(2, dec!(2)), trade(3, dec!(3))];
    assert_eq!(news(Prices::Fo, &packed(&messages)), expected);
}

#[test]
fn a_damaged_message_is_skipped_alone() {
    let good = message(7208, &counted(&[narrow(35001, 380)]));
    let short = message(17208, &[0, 1, 0, 0, 0]);
    let out = read(Prices::Fo, &packet(&[good.clone(), short, good.clone()]));
    assert_eq!((out.news.len(), out.unreadable), (2, 1));

    let mut damaged = packed(std::slice::from_ref(&good));
    damaged[6] = 255;
    let blocks = [vec![2, 0, 0, 2], damaged[4..].to_vec(), packet(&[good])[4..].to_vec()].concat();
    let out = read(Prices::Fo, &blocks);
    assert_eq!((out.news.len(), out.unreadable), (1, 1));
}

#[test]
fn no_packet_can_stop_the_program() {
    let good = packet(&[message(7208, &counted(&[narrow(35001, 380)])), message(1833, &day(&[vec![0; 86]], 0))]);
    let also_good = packed(&[message(7207, &counted(&[vec![0; 72]]))]);
    for packet in [good, also_good] {
        for length in 0..packet.len() {
            read(Prices::Fo, &packet[..length]);
            for damage in [0, 127, 255] {
                let mut damaged = packet.clone();
                damaged[length] = damage;
                read(Prices::Cash, &damaged);
                read(Prices::Fo, &damaged);
            }
        }
    }
}

#[test]
fn messages_without_prices_are_counted() {
    let other = read(Prices::Fo, &packet(&[message(7211, &[0; 20])]));
    assert_eq!((other.news.len(), other.unreadable, other.unused), (0, 0, 1));
    // this one says that it is longer than the packet, and that is no damage
    let mut open_interest = message(17130, &[0; 100]);
    open_interest[LENGTH + 1] += 12;
    let out = read(Prices::Fo, &packet(&[open_interest]));
    assert_eq!((out.unreadable, out.unused), (0, 1));
}
