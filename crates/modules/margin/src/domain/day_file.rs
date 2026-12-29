//! The margin files of a day: how the exchanges name them, and which one is in use when there are several.

use std::cmp::Reverse;

use jiff::civil::Date;
use kernel::Segment;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileKind {
    Span(Segment),
    /// NSE's exposure rates for shares. BSE's futures and options take them too.
    ShareExposure,
    /// NSE's exposure rates for single options, which only its members get.
    OptionExposure,
    CurrencyExposure,
    CashRates,
    CommodityRates,
    /// The shares of each index, for cross margin.
    IndexShares,
    /// The indices whose futures may offset each other, for cross margin.
    IndexPairs,
}

impl FileKind {
    pub const ALL: [Self; 11] = [
        Self::CashRates,
        Self::Span(Segment::NseFo),
        Self::ShareExposure,
        Self::OptionExposure,
        Self::Span(Segment::NseCurrency),
        Self::CurrencyExposure,
        Self::Span(Segment::BseFo),
        Self::IndexShares,
        Self::IndexPairs,
        Self::Span(Segment::Mcx),
        Self::CommodityRates,
    ];

    /// Kept in the database with every file.
    pub fn code(self) -> &'static str {
        match self {
            Self::Span(Segment::NseFo) => "span NSEFO",
            Self::Span(Segment::NseCurrency) => "span NSECD",
            Self::Span(Segment::BseFo) => "span BSEFO",
            Self::Span(Segment::Mcx) => "span MCX",
            Self::Span(Segment::NseCash | Segment::BseCash) => "span of shares",
            Self::ShareExposure => "exposure of shares",
            Self::OptionExposure => "exposure of options",
            Self::CurrencyExposure => "exposure of currencies",
            Self::CashRates => "cash rates",
            Self::CommodityRates => "commodity rates",
            Self::IndexShares => "shares of indices",
            Self::IndexPairs => "pairs of indices",
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Span(segment) => format!("{segment} SPAN"),
            Self::ShareExposure => "Share exposure rates".into(),
            Self::OptionExposure => "Option exposure rates".into(),
            Self::CurrencyExposure => "Currency exposure rates".into(),
            Self::CashRates => "Cash margin rates".into(),
            Self::CommodityRates => "MCX margin rates".into(),
            Self::IndexShares => "Shares of indices".into(),
            Self::IndexPairs => "Pairs of indices".into(),
        }
    }

    /// The segment whose trading days the file follows.
    pub fn segment(self) -> Segment {
        match self {
            Self::Span(segment) => segment,
            Self::ShareExposure | Self::OptionExposure => Segment::NseFo,
            Self::CurrencyExposure => Segment::NseCurrency,
            Self::CashRates => Segment::NseCash,
            Self::CommodityRates => Segment::Mcx,
            Self::IndexShares | Self::IndexPairs => Segment::BseFo,
        }
    }

    /// What margins are like without it, for a file that they can do without.
    pub fn without_it(self) -> Option<&'static str> {
        match self {
            Self::OptionExposure => Some("without it, sold options pay the rates of the general rule"),
            Self::IndexShares => Some("without it, index futures get no cross margin"),
            Self::IndexPairs => Some("without it, futures of two indices get no cross margin"),
            _ => None,
        }
    }

    /// The number that the exchange gives the first file of a day, for a kind where the first one matters.
    pub fn first_edition(self) -> Option<u8> {
        match self {
            Self::Span(Segment::BseFo) => Some(0),
            Self::Span(_) => Some(1),
            _ => None,
        }
    }

    /// Whether the file in use is normally the one made on the evening before.
    pub fn is_of_the_evening_before(self) -> bool {
        matches!(self, Self::IndexShares | Self::IndexPairs)
    }
}

/// One of the files of a kind that an exchange makes in a day. Later ones have a higher edition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DayFile {
    pub kind: FileKind,
    pub edition: u8,
}

/// The edition of the file made after the close.
const AFTER_CLOSE: u8 = 100;

impl DayFile {
    pub fn after_close(kind: FileKind) -> Self {
        Self { kind, edition: AFTER_CLOSE }
    }

    pub fn is_after_close(self) -> bool {
        self.edition == AFTER_CLOSE
    }
}

/// What a file is by its name, and the day it was made on.
pub fn recognise(file_name: &str) -> Option<(DayFile, Date)> {
    use FileKind::{
        CashRates, CommodityRates, CurrencyExposure, IndexPairs, IndexShares, OptionExposure, ShareExposure, Span,
    };
    const YEAR_FIRST: &str = "%Y%m%d";
    const DAY_FIRST: &str = "%d%m%Y";
    const SHORT_YEAR: &str = "%d%m%y";
    let name = file_name.to_lowercase();
    // what stands before the date, how the date is written, and what may stand after it
    type After = fn(&str) -> Option<u8>;
    let names: [(&str, &str, After, FileKind); 12] = [
        ("nsccl.", YEAR_FIRST, nse_edition, Span(Segment::NseFo)),
        ("nsccl_x.", YEAR_FIRST, nse_edition, Span(Segment::NseCurrency)),
        ("nsccl_ix.", YEAR_FIRST, nse_edition, Span(Segment::NseCurrency)),
        ("bserisk", YEAR_FIRST, bse_edition, Span(Segment::BseFo)),
        ("mcxrpf-", YEAR_FIRST, mcx_edition, Span(Segment::Mcx)),
        ("ael_", DAY_FIRST, only_csv, ShareExposure),
        ("f_ael_opt_contracts_", DAY_FIRST, only_csv, OptionExposure),
        ("cdsael_", DAY_FIRST, only_csv, CurrencyExposure),
        ("c_var1_", DAY_FIRST, |after| number(after.strip_prefix('_')?.strip_suffix(".dat")?), CashRates),
        ("margin detail report ", YEAR_FIRST, only_csv, CommodityRates),
        ("iw_", SHORT_YEAR, text_or_nothing, IndexShares),
        ("ib_", SHORT_YEAR, text_or_nothing, IndexPairs),
    ];
    names.iter().find_map(|(before, format, after, kind)| {
        let digits = if *format == SHORT_YEAR { 6 } else { 8 };
        let (date, rest) = name.strip_prefix(before)?.split_at_checked(digits)?;
        let date = Date::strptime(format, date).ok()?;
        Some((DayFile { kind: *kind, edition: after(rest)? }, date))
    })
}

fn only_csv(after: &str) -> Option<u8> {
    (after == ".csv").then_some(0)
}

/// The clearing corporation's downloads have no ending.
fn text_or_nothing(after: &str) -> Option<u8> {
    matches!(after, "" | ".txt" | ".csv").then_some(0)
}

fn number(text: &str) -> Option<u8> {
    text.parse().ok().filter(|n| *n < AFTER_CLOSE)
}

/// `.i01.spn` in the day, `.s.spn` after the close.
fn nse_edition(after: &str) -> Option<u8> {
    match after.strip_prefix('.')?.strip_suffix(".spn")? {
        "s" => Some(AFTER_CLOSE),
        during => number(during.strip_prefix('i')?),
    }
}

/// `-0930-02-i.spn`: the time it was made at, its number and whether the day ends with it. `-02.spn` is the short form.
fn mcx_edition(after: &str) -> Option<u8> {
    let parts: Vec<&str> = after.strip_prefix('-')?.strip_suffix(".spn")?.split('-').collect();
    match parts[..] {
        [edition] => number(edition),
        [time, edition, "i" | "e"] if time.len() == 4 && time.bytes().all(|b| b.is_ascii_digit()) => number(edition),
        _ => None,
    }
}

/// `-00.spn` in the day, `-final.spn` after the close, or the same with `.xml`.
fn bse_edition(after: &str) -> Option<u8> {
    match after.strip_suffix(".spn").or_else(|| after.strip_suffix(".xml"))? {
        "" => Some(0),
        "-final" => Some(AFTER_CLOSE),
        during => number(during.strip_prefix('-')?),
    }
}

/// A file that was stored for the calculations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredFile {
    pub file: DayFile,
    pub made_on: Date,
    pub name: String,
    /// Tells two contents of one name apart.
    pub hash: String,
}

/// The files of `kind` that can serve on `day`, the newest first. The live margin follows the exchange through the day
/// and takes the first of them that can be read. The last ones are those of `previous`, the trading day before.
pub fn newest_first(files: &[StoredFile], kind: FileKind, previous: Date, day: Date) -> Vec<&StoredFile> {
    let mut out: Vec<_> =
        files.iter().filter(|f| f.file.kind == kind && (f.made_on == day || f.made_on == previous)).collect();
    out.sort_by_key(|f| Reverse((f.made_on, f.file.edition)));
    out
}

/// The day's first file: the exchange compares the peak and the end of the day with the margin of the start of the day.
/// Without one of the day itself it is the last one of the day before.
pub fn first_of_the_day<'f>(newest_first: &[&'f StoredFile], day: Date) -> Option<&'f StoredFile> {
    newest_first.iter().rfind(|f| f.made_on == day).or(newest_first.first()).copied()
}

/// The SPAN file that positions in the ban period are judged by: the one made at 14:00, which is the fourth of the day.
/// Before that it is the newest one, and without it the first one after it.
pub fn for_the_ban_period(files: &[StoredFile], kind: FileKind, day: Date) -> Option<&StoredFile> {
    let at_14 = kind.first_edition()? + 3;
    let of_the_day = || files.iter().filter(move |f| f.file.kind == kind && f.made_on == day);
    let until_then = of_the_day().filter(|f| f.file.edition <= at_14).max_by_key(|f| f.file.edition);
    until_then.or_else(|| of_the_day().min_by_key(|f| f.file.edition))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const FRIDAY: Date = date(2027, 1, 1);
    const MONDAY: Date = date(2027, 1, 4);
    const NSE: FileKind = FileKind::Span(Segment::NseFo);

    #[test]
    fn the_ban_period_goes_by_the_file_of_14_00() {
        let file = |edition| StoredFile {
            file: DayFile { kind: NSE, edition },
            made_on: MONDAY,
            name: String::new(),
            hash: edition.to_string(),
        };
        let chosen = |editions: &[u8]| {
            let files: Vec<_> = editions.iter().map(|e| file(*e)).collect();
            for_the_ban_period(&files, NSE, MONDAY).map(|f| f.file.edition)
        };
        assert_eq!(chosen(&[1, 2, 3, 4, 5, AFTER_CLOSE]), Some(4));
        assert_eq!((chosen(&[1, 2]), chosen(&[AFTER_CLOSE, 5]), chosen(&[])), (Some(2), Some(5), None));
        assert_eq!(for_the_ban_period(&[file(4)], NSE, FRIDAY), None);
    }

    #[test]
    fn files_are_known_by_the_names_the_exchanges_give_them() {
        for (name, kind, edition) in [
            ("nsccl.20270104.i01.spn", NSE, 1),
            ("nsccl.20270104.s.spn", NSE, AFTER_CLOSE),
            ("nsccl_x.20270104.i06.spn", FileKind::Span(Segment::NseCurrency), 6),
            ("nsccl_ix.20270104.s.spn", FileKind::Span(Segment::NseCurrency), AFTER_CLOSE),
            ("BSERISK20270104-00.XML", FileKind::Span(Segment::BseFo), 0),
            ("BSERISK20270104-FINAL.spn", FileKind::Span(Segment::BseFo), AFTER_CLOSE),
            ("MCXRPF-20270104-0930-02-I.spn", FileKind::Span(Segment::Mcx), 2),
            ("MCXRPF-20270104-1740-06-E.spn", FileKind::Span(Segment::Mcx), 6),
            ("MCXRPF-20270104-03.spn", FileKind::Span(Segment::Mcx), 3),
            ("ael_04012027.csv", FileKind::ShareExposure, 0),
            ("F_AEL_OPT_CONTRACTS_04012027.csv", FileKind::OptionExposure, 0),
            ("CDSael_04012027.csv", FileKind::CurrencyExposure, 0),
            ("C_VAR1_04012027_6.DAT", FileKind::CashRates, 6),
            ("Margin Detail Report 20270104.csv", FileKind::CommodityRates, 0),
            ("IW_040127", FileKind::IndexShares, 0),
            ("IB_040127.txt", FileKind::IndexPairs, 0),
        ] {
            assert_eq!(recognise(name), Some((DayFile { kind, edition }, MONDAY)), "{name}");
        }
        for name in [
            "nsccl.20271301.s.spn",
            "nsccl.20270104.x.spn",
            "nsccl.20270104.s.zip",
            "MCXRPF-20270104-0930-02.spn",
            "MCXRPF-20270104-02-0930-I.spn",
            "ael_.csv",
            "C_VAR1_é",
            "IW_0401",
            "IW_04012027",
            "",
        ] {
            assert_eq!(recognise(name), None, "{name}");
        }
    }

    fn files(all: &[(FileKind, Date, u8)]) -> Vec<StoredFile> {
        let file = |(kind, made_on, edition): &(FileKind, Date, u8)| StoredFile {
            file: DayFile { kind: *kind, edition: *edition },
            made_on: *made_on,
            name: String::new(),
            hash: String::new(),
        };
        all.iter().map(file).collect()
    }

    type Short = (Date, u8);

    /// The files in the order in which they are tried, and the day's first one.
    fn chosen(all: &[(FileKind, Date, u8)]) -> (Vec<Short>, Option<Short>) {
        let (files, short) = (files(all), |f: &StoredFile| (f.made_on, f.file.edition));
        let newest = newest_first(&files, NSE, FRIDAY, MONDAY);
        (newest.iter().map(|f| short(f)).collect(), first_of_the_day(&newest, MONDAY).map(short))
    }

    #[test]
    fn r15_the_live_margin_takes_the_newest_file_and_the_peak_the_first() {
        let all =
            [(NSE, FRIDAY, AFTER_CLOSE), (NSE, MONDAY, 1), (NSE, MONDAY, 3), (FileKind::ShareExposure, MONDAY, 9)];
        let newest = vec![(MONDAY, 3), (MONDAY, 1), (FRIDAY, AFTER_CLOSE)];
        assert_eq!(chosen(&all), (newest, Some((MONDAY, 1))));
    }

    #[test]
    fn e1_without_a_file_of_the_day_the_last_one_of_the_day_before_is_used() {
        let last = (FRIDAY, AFTER_CLOSE);
        assert_eq!(chosen(&[(NSE, FRIDAY, 5), (NSE, FRIDAY, AFTER_CLOSE)]), (vec![last, (FRIDAY, 5)], Some(last)));
        assert_eq!(chosen(&[(NSE, date(2026, 12, 31), 5)]), (vec![], None), "older ones say too little");
    }
}
