//! Today's prices in one file, so that a restart during the day does not lose them.
//!
//! One line for each fact, its parts separated by spaces. The last line has the number of lines before it, so a file that
//! was cut off is recognised.

use std::fmt::Write as _;
use std::io::{self, ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::str::{FromStr, SplitWhitespace};

use jiff::Timestamp;
use kernel::{Exchange, Segment};

use crate::application::market::{Kept, KeptIndex, KeptPrice, KeptRatio, KeptTrade};
use crate::application::ports::PriceStore;
use crate::domain::news::Mark;

/// Stands where there is nothing.
const NOTHING: &str = "-";
/// First line. A program that writes in another way changes the number.
const FORMAT: &str = "prices 1";

pub struct SavedPrices {
    file: PathBuf,
}

impl SavedPrices {
    pub fn new(folder: &Path) -> Self {
        Self { file: folder.join("prices") }
    }
}

impl PriceStore for SavedPrices {
    /// The old file stays until the new one is complete on the disk.
    fn save(&self, kept: &Kept) -> io::Result<()> {
        let unfinished = self.file.with_extension("unfinished");
        let mut file = std::fs::File::create(&unfinished)?;
        file.write_all(write(kept).as_bytes())?;
        file.sync_all()?;
        std::fs::rename(&unfinished, &self.file)
    }

    fn load(&self) -> io::Result<Option<Kept>> {
        match std::fs::read_to_string(&self.file) {
            Ok(text) => read(&text).map(Some).ok_or_else(|| io::Error::new(ErrorKind::InvalidData, "it is damaged")),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }
}

fn write(kept: &Kept) -> String {
    let mut out = format!("{FORMAT}\n");
    for (segment, date) in &kept.days {
        let _ = writeln!(out, "day {} {date}", segment.code());
    }
    for price in &kept.prices {
        let close = or_nothing(price.official_close.as_ref());
        let _ = write!(out, "price {} {close}", price.contract_id);
        if let Some(KeptTrade { price, mark, heard_at, forward }) = &price.last {
            let kind = if matches!(mark, Mark::Time(_)) { "time" } else { "quantity" };
            let _ = write!(out, " {price} {kind} {} {heard_at} {}", mark.number(), or_nothing(forward.as_ref()));
        }
        out.push('\n');
    }
    for KeptIndex { exchange, underlying_id, value, heard_at } in &kept.indexes {
        let _ = writeln!(out, "index {} {underlying_id} {value} {heard_at}", exchange.code());
    }
    for KeptRatio { exchange, underlying_id, expiry, ratio } in &kept.ratios {
        let _ = writeln!(out, "ratio {} {underlying_id} {expiry} {ratio}", exchange.code());
    }
    let lines = out.lines().count();
    let _ = writeln!(out, "end {lines}");
    out
}

fn or_nothing<T: ToString>(value: Option<&T>) -> String {
    value.map_or_else(|| NOTHING.into(), T::to_string)
}

/// `None` when anything in it cannot be understood: half a day of prices would look like a whole one.
fn read(text: &str) -> Option<Kept> {
    let (body, end) = text.strip_suffix('\n')?.rsplit_once('\n')?;
    let mut lines = body.lines();
    if lines.next()? != FORMAT || end != format!("end {}", body.lines().count()) {
        return None;
    }
    let mut out = Kept::default();
    for line in lines {
        let mut parts = line.split_whitespace();
        match parts.next()? {
            "day" => out.days.push((next(&mut parts)?, next(&mut parts)?)),
            "price" => {
                let (contract_id, official_close) = (next(&mut parts)?, next_or_nothing(&mut parts)?);
                let last = if let Some(price) = parts.next() { Some(trade(price, &mut parts)?) } else { None };
                out.prices.push(KeptPrice { contract_id, last, official_close });
            }
            "index" => out.indexes.push(KeptIndex {
                exchange: exchange(parts.next()?)?,
                underlying_id: next(&mut parts)?,
                value: next(&mut parts)?,
                heard_at: next(&mut parts)?,
            }),
            "ratio" => out.ratios.push(KeptRatio {
                exchange: exchange(parts.next()?)?,
                underlying_id: next(&mut parts)?,
                expiry: next(&mut parts)?,
                ratio: next(&mut parts)?,
            }),
            _ => return None,
        }
        if parts.next().is_some() {
            return None;
        }
    }
    Some(out)
}

fn trade(price: &str, rest: &mut SplitWhitespace) -> Option<KeptTrade> {
    let mark = match rest.next()? {
        "time" => Mark::Time(next(rest)?),
        "quantity" => Mark::Quantity(next(rest)?),
        _ => return None,
    };
    let heard_at: Timestamp = next(rest)?;
    Some(KeptTrade { price: price.parse().ok()?, mark, heard_at, forward: next_or_nothing(rest)? })
}

fn next<T: FromStr>(parts: &mut SplitWhitespace) -> Option<T> {
    parts.next()?.parse().ok()
}

fn next_or_nothing<T: FromStr>(parts: &mut SplitWhitespace) -> Option<Option<T>> {
    match parts.next()? {
        NOTHING => Some(None),
        text => text.parse().ok().map(Some),
    }
}

fn exchange(code: &str) -> Option<Exchange> {
    Segment::ALL.into_iter().map(Segment::exchange).find(|e| e.code() == code)
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;
    use crate::application::market::tests::market_with_prices;

    fn sample() -> Kept {
        let mut kept = market_with_prices().keep();
        let heard_at = Timestamp::from_nanosecond(1_798_518_600_123_456_789).unwrap();
        let last = KeptTrade { price: dec!(-12.50), mark: Mark::Quantity(75), heard_at, forward: None };
        kept.prices.push(KeptPrice { contract_id: 99, last: Some(last), official_close: None });
        kept
    }

    #[test]
    fn after_a_restart_the_prices_are_back() {
        let folder = std::env::temp_dir().join(format!("saved-prices-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let store = SavedPrices::new(&folder);
        assert_eq!(store.load().unwrap(), None, "the first start");
        let kept = sample();
        assert!(!kept.days.is_empty() && !kept.indexes.is_empty() && !kept.ratios.is_empty());
        store.save(&Kept::default()).unwrap();
        store.save(&kept).unwrap();
        assert_eq!(store.load().unwrap(), Some(kept));
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(store.save(&sample()).is_err(), "nowhere to write");
    }

    #[test]
    fn a_file_that_was_cut_off_or_changed_is_not_used() {
        let text = write(&sample());
        for length in 0..text.len() {
            assert_eq!(read(&text[..length]), None, "{length}");
        }
        let line = text.lines().find(|l| l.starts_with("price")).unwrap();
        assert_eq!(read(&text.replace(line, "")), None);
        assert_eq!(read(&text.replace(line, &format!("{line} 1"))), None);
        assert_eq!(read(&text.replace(FORMAT, "prices 2")), None, "of another version of the program");
    }
}
