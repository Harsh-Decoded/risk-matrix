//! The messages of NSE that say something about prices.

use jiff::ToSpan;
use jiff::civil::{Date, date};
use kernel::ist;
use reference::{Identity, Side};
use rust_decimal::Decimal;

use crate::adapters::bytes::{i16_at, i32_at, text_at};
use crate::domain::news::{ContractName, Mark, News, Reading};

/// NSE counts seconds from the start of this day, on a clock in India.
const FIRST_DAY: Date = date(1980, 1, 1);
const SECONDS_A_DAY: i64 = 86_400;
const NANOSECONDS: i64 = 1_000_000_000;

/// A message with prices and depth has room for this many contracts.
const CONTRACTS: usize = 2;
/// The length of one contract in it, with quantities of 32 and of 64 bits.
const NARROW: usize = 214;
const WIDE: usize = 258;

/// The length of one contract in the message with the prices of the day. NSE has made it longer twice.
const DAY_LENGTHS: [usize; 3] = [86, 82, 74];
const DAY_CONTRACTS: usize = 4;
const CASH_DAY_LENGTHS: [usize; 1] = [62];
const CASH_DAY_CONTRACTS: usize = 7;

const INDEX_LENGTH: usize = 72;
const INDEX_NAME: usize = 22;

/// NSE's names for the indices that have futures or options, and the symbol of these. NSE writes one of them in
/// different ways.
const INDICES: [(&str, &str); 6] = [
    ("NIFTY 50", "NIFTY"),
    ("NIFTY BANK", "BANKNIFTY"),
    ("NIFTY FIN SERVICE", "FINNIFTY"),
    ("NIFTY MIDCAP SELECT", "MIDCPNIFTY"),
    ("NIFTY MID SELECT", "MIDCPNIFTY"),
    ("NIFTY NEXT 50", "NIFTYNXT50"),
];

/// How a segment of NSE writes its prices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prices {
    Cash,
    Fo,
    Currency,
}

impl Prices {
    fn decimals(self) -> u32 {
        match self {
            Self::Cash | Self::Fo => 2,
            Self::Currency => 7,
        }
    }

    fn price(self, number: i32) -> Decimal {
        Decimal::new(number.into(), self.decimals())
    }

    /// `None` when the message is damaged. What was read before the damage counts.
    pub fn read(self, code: u16, body: &[u8], out: &mut Reading) -> Option<()> {
        match code {
            7208 => self.depth(body, false, out),
            17208 | 18705 => self.depth(body, true, out),
            7214 | 18710 => self.auction(body, out),
            1833 | 11833 | 18201 if self == Self::Cash => self.cash_day(body, out),
            1833 | 11833 | 18201 => self.derivatives_day(body, out),
            7207 => self.indices(body, out),
            _ => {
                out.unused += 1;
                Some(())
            }
        }
    }

    /// The last trade and the best bids and offers of up to two contracts. The message has room for both, or only for
    /// those it carries.
    fn depth(self, body: &[u8], wide: bool, out: &mut Reading) -> Option<()> {
        let count = usize::try_from(i16_at(body, 0)?).ok()?.min(CONTRACTS);
        let room = body.len() - 2;
        let wide = wide || room >= CONTRACTS * WIDE || (WIDE..CONTRACTS * NARROW).contains(&room);
        let least = if wide { WIDE } else { NARROW };
        let length = if room >= CONTRACTS * least { room / CONTRACTS } else { least };
        let (last, time) = if wide { (16, 30) } else { (12, 26) };
        (0..count).try_for_each(|n| self.trade(contract(body, 2, length, n)?, last, time, out))
    }

    /// The same during a call auction.
    fn auction(self, body: &[u8], out: &mut Reading) -> Option<()> {
        const LEAST: usize = 168;
        let count = usize::try_from(i16_at(body, 0)?).ok()?.min(CONTRACTS);
        let length = (body.len() - 2) / CONTRACTS;
        if length < LEAST {
            return None;
        }
        (0..count).try_for_each(|n| self.trade(contract(body, 2, length, n)?, 24, 38, out))
    }

    fn trade(self, contract: &[u8], last: usize, time: usize, out: &mut Reading) -> Option<()> {
        let token = i64::from(i32_at(contract, 0)?);
        let (price, seconds) = (self.price(i32_at(contract, last)?), i32_at(contract, time)?);
        // an unused place has no token
        if token > 0 {
            out.news.push(News::Trade { token, price, mark: Mark::Time(moment(seconds)) });
        }
        Some(())
    }

    /// The prices of the finished day, with the official close. These messages name the contract.
    fn derivatives_day(self, body: &[u8], out: &mut Reading) -> Option<()> {
        for r in day_contracts(body, &DAY_LENGTHS, DAY_CONTRACTS)? {
            let (symbol, side) = (text_at(r, 6, 10)?, text_at(r, 24, 2)?);
            let (expiry, strike) = (day(i32_at(r, 16)?)?, self.price(i32_at(r, 20)?));
            let identity = match side.as_str() {
                "CE" => Identity::Option { symbol, expiry, strike, side: Side::Call },
                "PE" => Identity::Option { symbol, expiry, strike, side: Side::Put },
                _ => Identity::Future { symbol, expiry },
            };
            out.news
                .push(News::Close { contract: ContractName::Identity(identity), price: self.price(i32_at(r, 42)?) });
        }
        Some(())
    }

    fn cash_day(self, body: &[u8], out: &mut Reading) -> Option<()> {
        /// Odd lots, spot and auction trade beside the normal market and have closing prices of their own.
        const OTHER_MARKETS: [i16; 3] = [2, 3, 4];
        for r in day_contracts(body, &CASH_DAY_LENGTHS, CASH_DAY_CONTRACTS)? {
            if OTHER_MARKETS.contains(&i16_at(r, 12)?) {
                continue;
            }
            let identity = Identity::Cash { symbol: text_at(r, 0, 10)?, series: Some(text_at(r, 10, 2)?) };
            out.news
                .push(News::Close { contract: ContractName::Identity(identity), price: self.price(i32_at(r, 26)?) });
        }
        Some(())
    }

    fn indices(self, body: &[u8], out: &mut Reading) -> Option<()> {
        let count = usize::try_from(i16_at(body, 0)?).ok()?;
        (0..count).try_for_each(|n| {
            let r = contract(body, 2, INDEX_LENGTH, n)?;
            let name = text_at(r, 0, INDEX_NAME)?.to_uppercase();
            let value = self.price(i32_at(r, INDEX_NAME)?);
            if let Some((_, symbol)) = INDICES.iter().find(|(known, _)| *known == name) {
                out.news.push(News::Index { symbol: (*symbol).into(), value });
            }
            Some(())
        })
    }
}

/// The `n`th of the parts of `length` bytes that start at `from`.
fn contract(body: &[u8], from: usize, length: usize, n: usize) -> Option<&[u8]> {
    let start = from + n * length;
    body.get(start..start + length)
}

/// The contracts of a message with the prices of the day. It carries as many as it says, or always the room for all.
/// Which length fits tells how NSE wrote it; with some bytes left over, the one that leaves the fewest.
fn day_contracts<'a>(body: &'a [u8], lengths: &[usize], most: usize) -> Option<Vec<&'a [u8]>> {
    let count = usize::try_from(i16_at(body, 2)?).ok()?.min(most);
    let room = body.len() - 4;
    if count == 0 {
        return Some(Vec::new());
    }
    let exact = lengths.iter().find(|length| room == count * **length || room == most * **length);
    let length = exact.or_else(|| {
        lengths.iter().filter(|length| room >= count * **length).min_by_key(|length| room - count * **length)
    })?;
    (0..count).map(|n| contract(body, 4, *length, n)).collect()
}

/// Zero stands for "never".
fn moment(seconds: i32) -> i64 {
    let since_1970 = ist::at(FIRST_DAY, 0, 0).as_second() + i64::from(seconds);
    if seconds <= 0 { 0 } else { since_1970 * NANOSECONDS }
}

fn day(seconds: i32) -> Option<Date> {
    FIRST_DAY.checked_add((i64::from(seconds) / SECONDS_A_DAY).days()).ok()
}
