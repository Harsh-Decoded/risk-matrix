//! The margin files of a day: how the exchanges name them, and which one is in use when there are several.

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
}

impl FileKind {
    pub const ALL: [Self; 9] = [
        Self::CashRates,
        Self::Span(Segment::NseFo),
        Self::ShareExposure,
        Self::OptionExposure,
        Self::Span(Segment::NseCurrency),
        Self::CurrencyExposure,
        Self::Span(Segment::BseFo),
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
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Span(segment) => format!("{segment} SPAN"),
            Self::ShareExposure => "Exposure rates of shares".into(),
            Self::OptionExposure => "Exposure rates of options".into(),
            Self::CurrencyExposure => "Exposure rates of currencies".into(),
            Self::CashRates => "Cash margin rates".into(),
            Self::CommodityRates => "MCX margin rates".into(),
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
        }
    }

    /// Whether margins can be calculated without it.
    pub fn is_optional(self) -> bool {
        self == Self::OptionExposure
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
    pub fn is_after_close(self) -> bool {
        self.edition == AFTER_CLOSE
    }
}

/// What a file is by its name, and the day it was made on.
pub fn recognise(file_name: &str) -> Option<(DayFile, Date)> {
    use FileKind::{CashRates, CommodityRates, CurrencyExposure, OptionExposure, ShareExposure, Span};
    let name = file_name.to_lowercase();
    // what stands before the date, whether the year comes first in it, and what may stand after it
    type After = fn(&str) -> Option<u8>;
    let names: [(&str, bool, After, FileKind); 10] = [
        ("nsccl.", true, nse_edition, Span(Segment::NseFo)),
        ("nsccl_x.", true, nse_edition, Span(Segment::NseCurrency)),
        ("nsccl_ix.", true, nse_edition, Span(Segment::NseCurrency)),
        ("bserisk", true, bse_edition, Span(Segment::BseFo)),
        ("mcxrpf-", true, |after| number(after.strip_prefix('-')?.strip_suffix(".spn")?), Span(Segment::Mcx)),
        ("ael_", false, only_csv, ShareExposure),
        ("f_ael_opt_contracts_", false, only_csv, OptionExposure),
        ("cdsael_", false, only_csv, CurrencyExposure),
        ("c_var1_", false, |after| number(after.strip_prefix('_')?.strip_suffix(".dat")?), CashRates),
        ("margin detail report ", true, only_csv, CommodityRates),
    ];
    names.iter().find_map(|(before, year_first, after, kind)| {
        let (date, rest) = name.strip_prefix(before)?.split_at_checked(8)?;
        let date = Date::strptime(if *year_first { "%Y%m%d" } else { "%d%m%Y" }, date).ok()?;
        Some((DayFile { kind: *kind, edition: after(rest)? }, date))
    })
}

fn only_csv(after: &str) -> Option<u8> {
    (after == ".csv").then_some(0)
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

/// Which file of a day a calculation takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which {
    /// The live margin follows the exchange through the day.
    Newest,
    /// The exchange compares the day's peak and end with the margin of the start of the day.
    First,
}

/// The file of `kind` for `day`. Without one of the day itself it is the last one of `previous`, the trading day before.
pub fn choose(files: &[StoredFile], kind: FileKind, previous: Date, day: Date, which: Which) -> Option<&StoredFile> {
    let made_on = |date: Date| files.iter().filter(move |f| f.file.kind == kind && f.made_on == date);
    let of_day = match which {
        Which::Newest => made_on(day).max_by_key(|f| f.file.edition),
        Which::First => made_on(day).min_by_key(|f| f.file.edition),
    };
    of_day.or_else(|| made_on(previous).max_by_key(|f| f.file.edition))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const FRIDAY: Date = date(2027, 1, 1);
    const MONDAY: Date = date(2027, 1, 4);
    const NSE: FileKind = FileKind::Span(Segment::NseFo);

    #[test]
    fn files_are_known_by_the_names_the_exchanges_give_them() {
        for (name, kind, edition) in [
            ("nsccl.20270104.i01.spn", NSE, 1),
            ("nsccl.20270104.s.spn", NSE, AFTER_CLOSE),
            ("nsccl_x.20270104.i06.spn", FileKind::Span(Segment::NseCurrency), 6),
            ("nsccl_ix.20270104.s.spn", FileKind::Span(Segment::NseCurrency), AFTER_CLOSE),
            ("BSERISK20270104-00.XML", FileKind::Span(Segment::BseFo), 0),
            ("BSERISK20270104-FINAL.spn", FileKind::Span(Segment::BseFo), AFTER_CLOSE),
            ("MCXRPF-20270104-03.spn", FileKind::Span(Segment::Mcx), 3),
            ("ael_04012027.csv", FileKind::ShareExposure, 0),
            ("F_AEL_OPT_CONTRACTS_04012027.csv", FileKind::OptionExposure, 0),
            ("CDSael_04012027.csv", FileKind::CurrencyExposure, 0),
            ("C_VAR1_04012027_6.DAT", FileKind::CashRates, 6),
            ("Margin Detail Report 20270104.csv", FileKind::CommodityRates, 0),
        ] {
            assert_eq!(recognise(name), Some((DayFile { kind, edition }, MONDAY)), "{name}");
        }
        for name in ["nsccl.20271301.s.spn", "nsccl.20270104.x.spn", "nsccl.20270104.s.zip", "ael_.csv", "C_VAR1_é", ""]
        {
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

    fn chosen(all: &[(FileKind, Date, u8)], which: Which) -> Option<(Date, u8)> {
        choose(&files(all), NSE, FRIDAY, MONDAY, which).map(|f| (f.made_on, f.file.edition))
    }

    #[test]
    fn r15_the_live_margin_takes_the_newest_file_and_the_peak_the_first() {
        let all =
            [(NSE, FRIDAY, AFTER_CLOSE), (NSE, MONDAY, 1), (NSE, MONDAY, 3), (FileKind::ShareExposure, MONDAY, 9)];
        assert_eq!(chosen(&all, Which::Newest), Some((MONDAY, 3)));
        assert_eq!(chosen(&all, Which::First), Some((MONDAY, 1)));
    }

    #[test]
    fn e1_without_a_file_of_the_day_the_last_one_of_the_day_before_is_used() {
        let all = [(NSE, FRIDAY, 5), (NSE, FRIDAY, AFTER_CLOSE)];
        for which in [Which::Newest, Which::First] {
            assert_eq!(chosen(&all, which), Some((FRIDAY, AFTER_CLOSE)));
        }
        assert_eq!(chosen(&[(NSE, date(2026, 12, 31), 5)], Which::Newest), None, "older ones say too little");
    }
}
