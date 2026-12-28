//! MCX's broadcast. It tells every trade as it happens, and repeats the state of every contract after some seconds.

mod fast;
mod template;

use rust_decimal::Decimal;

use crate::application::ports::PacketReader;
use crate::domain::news::{Mark, News, Reading};

use fast::Fields;
pub use template::Templates;

/// MCX sends several prices as a "trade" and says with these numbers which one it is. Added up when they are equal. Only
/// the last trade is read: the others are the opening, highest and lowest price and yesterday's close.
const LAST_TRADE: i64 = 1;
/// Kind of an entry: a price of a trade, and not a bid, an offer or a quantity.
const TRADE: i64 = 2;
/// The entry is new, and neither a change nor a cancellation.
const NEW: i64 = 0;

pub struct McxReader {
    list: Templates,
}

impl McxReader {
    pub fn new(list: Templates) -> Self {
        Self { list }
    }
}

impl PacketReader for McxReader {
    fn read(&mut self, packet: &[u8], out: &mut Reading) {
        let mut at = 0;
        while at < packet.len() {
            let Ok(message) = fast::message(&self.list, packet, &mut at) else {
                out.unreadable += 1;
                return;
            };
            match message {
                Some(("DepthIncremental", fields)) => {
                    for entry in fields.sequence("MDIncGrp") {
                        out.news.extend(new_trade(entry));
                    }
                }
                Some(("DepthSnapshot", fields)) => {
                    let token = fields.number("SecurityID");
                    // One that was made just before a trade can arrive after it. Its trade is older then, and whoever
                    // takes in the news leaves it out.
                    for entry in fields.sequence("MDSshGrp") {
                        if entry.number("TradeCondition").is_some_and(|c| c & LAST_TRADE != 0) {
                            out.news.extend(token.and_then(|token| trade(token, entry)));
                        }
                    }
                }
                Some(_) => out.unused += 1,
                None => {}
            }
        }
    }
}

fn new_trade(entry: &Fields) -> Option<News> {
    let which = entry.group("TradeEntryGrp").and_then(|g| g.number("TradeCondition")).unwrap_or(LAST_TRADE);
    let is_new = entry.number("MDUpdateAction").unwrap_or(NEW) == NEW;
    if is_new && which & LAST_TRADE != 0 { trade(entry.number("SecurityID")?, entry) } else { None }
}

fn trade(token: i64, entry: &Fields) -> Option<News> {
    if entry.number("MDEntryType") != Some(TRADE) {
        return None;
    }
    let price: Decimal = entry.decimal("MDEntryPx")?;
    // without a time it counts as older than any other
    let at = entry.number("MDEntryTime").unwrap_or(0);
    Some(News::Trade { token, price, mark: Mark::Time(at) })
}

#[cfg(test)]
mod tests;
