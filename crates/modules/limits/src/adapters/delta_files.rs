//! The deltas in the SPAN files that the margin module keeps.

use std::collections::HashMap;
use std::path::Path;

use jiff::civil::Date;
use kernel::Segment;
use margin::{FileKind, StoredFile, day_files, for_the_ban_period, span_file};
use reference::Identity;
use rust_decimal::Decimal;

/// The segments with futures and options on stocks.
pub const SEGMENTS: [Segment; 2] = [Segment::NseFo, Segment::BseFo];

/// What the files call the futures and options of these stocks: each with its number and the one of its stock.
pub type Names<'a> = HashMap<(Segment, &'a Identity), (i64, i64)>;

/// What a day's SPAN files say about the contracts of these stocks.
#[derive(Default)]
pub struct DayDeltas {
    pub has_files: bool,
    pub by_contract: HashMap<i64, Decimal>,
    /// The price of each stock when the file was made.
    pub prices: HashMap<i64, Decimal>,
}

/// Of each segment the first of `days` that has a file which can be read. Only contracts with a name are kept.
pub fn read(files: &[StoredFile], folder: &Path, days: &[Date], names: &Names<'_>) -> DayDeltas {
    let mut out = DayDeltas::default();
    for segment in SEGMENTS {
        let of_days = days.iter().filter_map(|day| for_the_ban_period(files, FileKind::Span(segment), *day));
        let open = |file: &StoredFile| match day_files::read(folder, file) {
            Ok(bytes) => span_file::read(&bytes).map(|f| f.file).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        for file in of_days {
            let risks = match open(file) {
                Ok(risks) => risks,
                Err(e) => {
                    let name = &file.name;
                    tracing::warn!(event = "bans.file_not_readable", file = %name, "a SPAN file cannot be read: {e}");
                    continue;
                }
            };
            out.has_files = true;
            for (identity, risk) in &risks.contracts {
                let Some((contract, stock)) = names.get(&(segment, identity)) else { continue };
                out.by_contract.insert(*contract, risk.delta);
                if let Some(price) = risk.underlying_value {
                    out.prices.entry(*stock).or_insert(price);
                }
            }
            break;
        }
    }
    out
}
