//! BSE's broadcast for cash and F&O.
//!
//! A packet holds messages of one kind. Most prices and quantities are written as the difference to the last trade
//! where that is short enough, so a message has no fixed length, and every field has to be passed to find the next
//! message.

use kernel::Segment;
use rust_decimal::Decimal;

use crate::adapters::bytes::{Cursor, at, u16_at};
use crate::application::ports::PacketReader;
use crate::domain::news::{Mark, News, Reading};

const HEADER: usize = 28;
const COUNT: usize = 26;

/// The market of one contract. The second kind has room for longer numbers of contracts, and is for cash only.
const MARKET: u32 = 2020;
const MARKET_OF_LONG_NUMBER: u32 = 2021;
const INDEX: [u32; 2] = [2011, 2012];

/// Stands in place of a difference that does not fit. The whole number follows.
const WHOLE: i16 = 32767;
const END_OF_BIDS: i16 = 32766;
const END_OF_OFFERS: i16 = -32766;
const LEVELS: usize = 5;

/// BSE's names for the indices that have futures or options, and the symbol of these.
const INDICES: [(&str, &str); 3] = [("SENSEX", "SENSEX"), ("BANKEX", "BANKEX"), ("SNSX50", "SENSEX50")];

pub struct BseReader {
    cash: bool,
}

/// The bytes of a whole number.
#[derive(Clone, Copy)]
enum Whole {
    Four = 4,
    Eight = 8,
}

use Whole::{Eight, Four};

impl BseReader {
    pub fn new(segment: Segment) -> Self {
        Self { cash: segment == Segment::BseCash }
    }

    fn market(&self, long_number: bool, from: &mut Cursor) -> Option<News> {
        let token = if long_number { from.u64()?.try_into().ok()? } else { from.u32()?.into() };
        let _trades = from.u32()?;
        let traded_today = from.u64()?.try_into().ok()?;
        let _value = from.u64()?;
        // the unit of the value, the state of the session, the time of the message, a closing price whose meaning
        // during the day is not known, and the quantity of the last trade
        from.skip(1 + 27 + 8 + 4 + 8)?;
        let last = from.u32()?;
        // open, yesterday's close, high and low
        pass(from, [Four; 4])?;
        pass(from, [Four, Four, Eight])?;
        // all bids and all offers, the limits of the day, the average price
        pass(from, [Eight, Eight, Four, Four, Four])?;
        pass(from, [Four, Eight])?;
        from.skip(2)?;
        pass(from, [Eight])?;
        from.skip(2)?;
        pass(from, [Eight, Four, Eight, Four])?;
        self.depth(from, END_OF_BIDS)?;
        self.depth(from, END_OF_OFFERS)?;
        // nothing says when the last trade was, but the quantity of the day only grows
        Some(News::Trade { token, price: Decimal::new(last.into(), 2), mark: Mark::Quantity(traded_today) })
    }

    fn depth(&self, from: &mut Cursor, end: i16) -> Option<()> {
        for _ in 0..LEVELS {
            if from.next_is(end) {
                return from.skip(2);
            }
            // price, quantity, number of orders, and two that are not known
            pass(from, [Four, Eight, Four, Eight, if self.cash { Eight } else { Four }])?;
        }
        Some(())
    }
}

/// Goes past fields that are either a difference or a whole number.
fn pass<const N: usize>(from: &mut Cursor, fields: [Whole; N]) -> Option<()> {
    for whole in fields {
        if from.i16()? == WHOLE {
            from.skip(whole as usize)?;
        }
    }
    Some(())
}

/// `Some(None)` for an index without futures and options.
fn index(from: &mut Cursor) -> Option<Option<News>> {
    let _number = from.u32()?;
    // high, low, open, yesterday's close
    from.skip(16)?;
    let value = Decimal::new(from.u32()?.into(), 2);
    let name = from.text(7)?.to_uppercase();
    from.skip(9)?;
    let symbol = INDICES.iter().find(|(known, _)| *known == name).map(|(_, symbol)| *symbol);
    Some(symbol.map(|symbol| News::Index { symbol: symbol.into(), value }))
}

impl PacketReader for BseReader {
    fn read(&mut self, packet: &[u8], out: &mut Reading) {
        let (Some(kind), Some(count)) = (at(packet, 0).map(u32::from_be_bytes), u16_at(packet, COUNT)) else {
            out.unreadable += 1;
            return;
        };
        let is_market = kind == MARKET || (self.cash && kind == MARKET_OF_LONG_NUMBER);
        if !is_market && !(self.cash && INDEX.contains(&kind)) {
            out.unused += u64::from(count);
            return;
        }
        let mut from = Cursor::new(packet, HEADER);
        for _ in 0..count {
            let read = if is_market {
                self.market(kind == MARKET_OF_LONG_NUMBER, &mut from).map(Some)
            } else {
                index(&mut from)
            };
            let Some(news) = read else {
                // where the next message starts is not known either
                out.unreadable += 1;
                return;
            };
            out.news.extend(news);
        }
    }
}

#[cfg(test)]
mod tests;
