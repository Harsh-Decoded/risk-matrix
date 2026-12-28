//! Reads a recorded session of one line as if it came in now, and compares what it leaves with the closing prices that
//! the exchange published afterwards.

use std::collections::HashMap;
use std::{fmt, io};

use jiff::Timestamp;
use kernel::{Segment, ist};
use rust_decimal::{Decimal, dec};

use crate::application::market::{Market, Taken};
use crate::application::ports::PacketReader;
use crate::domain::news::Reading;

/// So many contracts are named one by one.
const NAMED: usize = 10;
const ONE_PERCENT: Decimal = dec!(0.01);

pub struct Packet {
    pub at: Timestamp,
    pub content: Vec<u8>,
}

pub trait Recording {
    /// `None` at the end.
    fn next(&mut self) -> io::Result<Option<Packet>>;

    /// What was recorded along with the packets of the line.
    fn skipped(&self) -> u64;
}

#[derive(Debug, Default, PartialEq)]
pub struct RecordingReport {
    pub first: Option<Timestamp>,
    pub last: Option<Timestamp>,
    pub packets: u64,
    pub skipped: u64,
    /// Why it was not read to its end.
    pub cut_off: Option<String>,
    pub unreadable: u64,
    pub taken: u64,
    pub unknown_contract: u64,
    pub other_day: u64,
    /// Contracts with a closing price in the exchange's file.
    pub with_close: usize,
    pub official: Agreement,
    pub last_trade: Agreement,
}

/// How prices from the line stand to the closing prices of the file.
#[derive(Debug, Default, PartialEq)]
pub struct Agreement {
    pub equal: usize,
    pub within_one_percent: usize,
    pub further: usize,
    /// The largest differences first.
    pub largest: Vec<Difference>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    pub contract_id: i64,
    pub from_line: Decimal,
    pub from_file: Decimal,
}

impl Difference {
    /// As a part of the price in the file.
    fn size(&self) -> Decimal {
        let difference = (self.from_line - self.from_file).abs();
        difference.checked_div(self.from_file.abs()).unwrap_or(Decimal::MAX)
    }
}

impl Agreement {
    fn of(prices: impl Iterator<Item = Difference>) -> Self {
        let mut out = Self::default();
        for price in prices {
            let size = price.size();
            if size.is_zero() {
                out.equal += 1;
                continue;
            }
            *(if size <= ONE_PERCENT { &mut out.within_one_percent } else { &mut out.further }) += 1;
            out.largest.push(price);
        }
        out.largest.sort_by_key(|d| (std::cmp::Reverse(d.size()), d.contract_id));
        out.largest.truncate(NAMED);
        out
    }

    fn count(&self) -> usize {
        self.equal + self.within_one_percent + self.further
    }
}

/// `market` has the contracts of the recorded day. `closes` are that day's closing prices by contract.
pub fn check_recording(
    segment: Segment,
    recording: &mut dyn Recording,
    reader: &mut dyn PacketReader,
    market: &Market,
    closes: &HashMap<i64, Decimal>,
) -> RecordingReport {
    let mut out = RecordingReport { with_close: closes.len(), ..RecordingReport::default() };
    let mut reading = Reading::default();
    loop {
        let packet = match recording.next() {
            Ok(Some(packet)) => packet,
            Ok(None) => break,
            Err(e) => {
                out.cut_off = Some(e.to_string());
                break;
            }
        };
        out.first = out.first.or(Some(packet.at));
        out.last = Some(packet.at);
        out.packets += 1;
        reading.clear();
        reader.read(&packet.content, &mut reading);
        out.unreadable += reading.unreadable;
        for news in &reading.news {
            *match market.take(segment, news, packet.at) {
                Taken::Yes => &mut out.taken,
                Taken::UnknownContract => &mut out.unknown_contract,
                Taken::OtherDay => &mut out.other_day,
            } += 1;
        }
    }
    out.skipped = recording.skipped();
    let quotes = || closes.iter().filter_map(|(id, close)| Some((*id, *close, market.quote(market.slot(*id)?))));
    let compare = |(contract_id, from_file, price): (i64, Decimal, Option<Decimal>)| {
        price.map(|from_line| Difference { contract_id, from_line, from_file })
    };
    out.official = Agreement::of(quotes().filter_map(|(id, close, q)| compare((id, close, q.official_close))));
    out.last_trade = Agreement::of(
        quotes().filter(|(_, _, q)| q.traded_today).filter_map(|(id, close, q)| compare((id, close, q.last))),
    );
    out
}

impl RecordingReport {
    /// The exchange's own closing price must arrive unchanged. A last trade may differ from it: most exchanges
    /// calculate the closing price from the trades of the last half hour.
    pub fn is_good(&self) -> bool {
        self.cut_off.is_none()
            && self.unreadable == 0
            && self.official.count() == self.official.equal
            && self.last_trade.count() > 0
    }

    /// `name` says what a contract is.
    pub fn in_words<'a>(&'a self, name: impl Fn(i64) -> String + 'a) -> impl fmt::Display + 'a {
        fmt::from_fn(move |f| {
            let time = |at: Option<Timestamp>| {
                at.map_or_else(|| "-".into(), |at| ist::from_utc(at).strftime("%d %b %Y %H:%M:%S").to_string())
            };
            writeln!(f, "{} to {}, {} packets", time(self.first), time(self.last), self.packets)?;
            if self.skipped > 0 {
                writeln!(f, "{} other packets in the recording were left out", self.skipped)?;
            }
            if let Some(reason) = &self.cut_off {
                writeln!(f, "The recording could not be read to its end: {reason}")?;
            }
            writeln!(f, "{} messages could not be read", self.unreadable)?;
            writeln!(
                f,
                "{} prices taken in, {} of contracts that are not loaded, {} of another day",
                self.taken, self.unknown_contract, self.other_day
            )?;
            writeln!(f, "{} contracts have a closing price in the exchange's file", self.with_close)?;
            for (title, of) in [("Official closes", &self.official), ("Last trades", &self.last_trade)] {
                writeln!(
                    f,
                    "{title}: {}, of these {} equal, {} within 1%, {} further away",
                    of.count(),
                    of.equal,
                    of.within_one_percent,
                    of.further
                )?;
                for d in &of.largest {
                    let name = name(d.contract_id);
                    writeln!(f, "  {name}: {} on the line, {} in the file", d.from_line, d.from_file)?;
                }
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::application::market::tests::{FUTURE, NEXT_FUTURE, at, market, nanoseconds};
    use crate::domain::news::{ContractName, Mark, News};

    struct Packets(Vec<Packet>);

    impl Recording for Packets {
        fn next(&mut self) -> io::Result<Option<Packet>> {
            if self.0.is_empty() { Err(io::Error::other("cut off")) } else { Ok(Some(self.0.remove(0))) }
        }

        fn skipped(&self) -> u64 {
            2
        }
    }

    /// Every byte of a packet is one message.
    struct Letters;

    impl PacketReader for Letters {
        fn read(&mut self, packet: &[u8], out: &mut Reading) {
            let trade = |id, price| {
                let mark = Mark::Time(nanoseconds(at(15, 0)));
                News::Trade { token: id + 1000, price, mark }
            };
            for letter in packet {
                match letter {
                    b'f' => out.news.push(trade(FUTURE, dec!(24100))),
                    b'n' => out.news.push(trade(NEXT_FUTURE, dec!(24200))),
                    b'c' => {
                        out.news.push(News::Close { contract: ContractName::Token(FUTURE + 1000), price: dec!(24105) })
                    }
                    b'u' => out.news.push(trade(77, dec!(1))),
                    _ => out.unreadable += 1,
                }
            }
        }
    }

    #[test]
    fn a_recorded_session_is_compared_with_the_closing_prices() {
        let packet = |hour, minute, content: &[u8]| Packet { at: at(hour, minute), content: content.to_vec() };
        let mut recording = Packets(vec![packet(15, 0, b"fnu?"), packet(15, 50, b"c")]);
        let closes = HashMap::from([(FUTURE, dec!(24105)), (NEXT_FUTURE, dec!(20000)), (99, dec!(5))]);
        let report = check_recording(Segment::NseFo, &mut recording, &mut Letters, &market(), &closes);

        assert_eq!((report.packets, report.unreadable, report.taken, report.unknown_contract), (2, 1, 3, 1));
        assert_eq!((report.official.equal, report.official.count()), (1, 1));
        let last = &report.last_trade;
        assert_eq!((last.equal, last.within_one_percent, last.further), (0, 1, 1));
        assert_eq!(last.largest[0].contract_id, NEXT_FUTURE, "the largest difference first");
        assert!(!report.is_good(), "it was cut off and has an unreadable message");
        let good = RecordingReport { cut_off: None, unreadable: 0, ..report };
        assert!(good.is_good());

        let words = good.in_words(|id| format!("contract {id}")).to_string();
        assert!(words.starts_with("29 Dec 2026 15:00:00 to 29 Dec 2026 15:50:00, 2 packets\n2 other"), "{words}");
        assert!(words.contains("contract 21: 24200 on the line, 20000 in the file"), "{words}");
    }
}
