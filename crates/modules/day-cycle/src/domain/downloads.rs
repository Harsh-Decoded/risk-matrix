//! Where the exchanges put the files of a day, and when they are asked for them.

use std::collections::BTreeMap;

use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, ToSpan};
use kernel::{Exchange, Segment, ist};
use margin::{DayFile, FileKind};
use reference::Calendar;

use crate::domain::input::Input;

/// Where a file lies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// Open to everybody.
    Web(String),
    /// On NSE's site for its members, by the names that the site itself uses.
    NseMembers { segment: &'static str, folder: &'static str, file: String },
    /// On MCX's file server for its members. A star in `file` stands for any text, and every such file is wanted.
    McxMembers { folder: String, file: String },
}

/// A file that a day needs, and what is known about it before it is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub input: Input,
    /// The day whose folder it goes into. A list that holds until a newer one comes has none.
    pub day: Option<Date>,
    pub source: Source,
    /// The dates that can stand in its name, the oldest and the best. It is asked for until one with the best is there.
    pub dates: (Date, Date),
    /// It is asked for from here on.
    pub from: Timestamp,
    /// And no longer from here on, because what lies there then is for the day after. `None` when its name says the day.
    pub until: Option<Timestamp>,
    /// By then it should be there.
    pub by: Timestamp,
    /// The name it is kept under. Files of a pattern keep their own.
    pub name: String,
}

const EVERY: SignedDuration = SignedDuration::from_mins(10);
/// Of the files that come out again and again during the day.
const EVERY_OF_THE_DAY: SignedDuration = SignedDuration::from_mins(5);
/// How late a file of the day may be before somebody should know.
const LATE: SignedDuration = SignedDuration::from_mins(60);

/// The editions of NSE's SPAN files and cash rates with the time of day when they come out. The first is made on the
/// evening before.
const EDITIONS: [(u8, i8, i8); 4] = [(2, 11, 0), (3, 12, 30), (4, 14, 0), (5, 15, 30)];
/// Currencies trade longer.
const LAST_OF_CURRENCIES: (u8, i8, i8) = (6, 17, 0);
const AFTER_CLOSE: (i8, i8) = (18, 0);

/// How people call the sites that want a login.
pub const NSE_MEMBERS: &str = "NSE's site for members";
pub const MCX_MEMBERS: &str = "MCX's file server";

const NSE: &str = "https://nsearchives.nseindia.com";
const BSE: &str = "https://www.bseindia.com";

/// Their contracts lie at one address, where a new file takes the place of the last one. NSE's have the day in their name.
pub const REPLACED: [Segment; 3] = [Segment::BseCash, Segment::BseFo, Segment::Mcx];

/// How long before and after today the list of company actions reaches.
const ACTIONS_BEFORE: i32 = 7;
const ACTIONS_AFTER: i32 = 30;

/// What the load has said about a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Said {
    Refused,
    /// It was loaded, and the very same file for an earlier day too.
    Old,
    /// It was loaded, and the trading day before has no file of its own. So nobody can tell whether this is that one.
    Unsure,
    New,
}

/// The last word of the load about a file of a day.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verdict {
    pub day: Date,
    pub file_name: String,
    /// Of what is in it. Of two files with one name, each has its own verdict.
    pub hash: String,
    pub said: Said,
    /// What was written after it is another file.
    pub at: Timestamp,
}

/// What is known of a file that lies there already.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    pub name: String,
    pub date: Option<Date>,
    pub by_hand: bool,
    /// `None` until the load has looked at it.
    pub said: Option<Said>,
}

/// A file that is still asked for.
#[derive(Debug, Clone)]
pub struct Missing {
    pub wanted: Wanted,
    /// What is there in its place, and is not good enough or not all.
    pub kept: Vec<Kept>,
    /// The files of a pattern at which the connection broke, and when it did so last.
    pub broken: BTreeMap<String, Timestamp>,
}

impl Source {
    /// The site that it lies on. Files of one site are fetched one after the other, and no site waits for another one.
    pub fn site(&self) -> &str {
        match self {
            Self::Web(url) => url.split('/').nth(2).unwrap_or_default(),
            Self::NseMembers { .. } => NSE_MEMBERS,
            Self::McxMembers { .. } => MCX_MEMBERS,
        }
    }
}

impl Wanted {
    pub fn every(&self) -> SignedDuration {
        match self.input {
            Input::Margin(f)
                if self.has_several() || f.kind.first_edition().is_some_and(|first| f.edition != first) =>
            {
                EVERY_OF_THE_DAY
            }
            _ => EVERY,
        }
    }

    /// Whether more than one file answers to it, and more can come at any time.
    pub fn has_several(&self) -> bool {
        matches!(&self.source, Source::McxMembers { file, .. } if file.contains('*'))
    }

    /// Whether a file of this kind is what is wanted.
    pub fn is_for(&self, input: Input) -> bool {
        match (self.input, input) {
            (Input::Margin(wanted), Input::Margin(found)) if self.has_several() => wanted.kind == found.kind,
            (wanted, found) => wanted == found,
        }
    }

    /// Whether nothing better can come.
    pub fn is_done_with(&self, kept: &Kept, now: Timestamp) -> bool {
        if self.has_several() || kept.said == Some(Said::Refused) {
            return false;
        }
        match kept.date {
            Some(date) => date == self.dates.1,
            // it lies where the one of the day before has lain. The load can tell whether it is another one, but not whether
            // that one was replaced once more on its day. Somebody who places a file has looked at it
            None => kept.by_hand || now >= self.by && kept.said == Some(Said::New),
        }
    }

    /// Whether a file with this date can be used at all.
    pub fn takes(&self, date: Option<Date>) -> bool {
        date.is_none_or(|d| (self.dates.0..=self.dates.1).contains(&d))
    }
}

impl Kept {
    /// Whether it can be the one of the day. Somebody who places a file has looked at it.
    fn is_believed(&self) -> bool {
        match self.said {
            Some(Said::New) => true,
            Some(Said::Unsure) | None => self.by_hand,
            Some(Said::Old | Said::Refused) => false,
        }
    }
}

impl Missing {
    /// Whether a file of this name is there and of use.
    pub fn has(&self, name: &str) -> bool {
        self.kept.iter().any(|k| k.name == name && k.said != Some(Said::Refused))
    }

    /// Puts the names of files in the order in which they are asked for. One at which the connection breaks every time must
    /// not keep the others away, so its turn comes after theirs.
    pub fn in_order(&self, mut names: Vec<String>) -> Vec<String> {
        names.sort_by_key(|name| self.broken.get(name).copied());
        names
    }

    /// The names of files that the load has refused, as long as nothing else has come in their place.
    pub fn refused(&self) -> impl Iterator<Item = &str> {
        self.kept.iter().map(|k| &k.name[..]).filter(|name| !self.has(name))
    }

    /// The name of the file that is in use until a better one comes.
    pub fn in_use(&self) -> Option<&str> {
        self.kept.iter().find(|k| k.is_believed()).map(|k| &k.name[..])
    }

    /// The newest of several.
    pub fn newest(&self) -> Option<&str> {
        self.kept.iter().map(|k| &k.name[..]).max()
    }
}

/// The lists that are not of one day. They are asked for once on every day.
pub fn lists(today: Date) -> Vec<Wanted> {
    let api = |input, name: &str, url: String| Wanted {
        input,
        day: None,
        source: Source::Web(url),
        dates: (today, today),
        from: ist::at(today, 6, 0),
        until: None,
        by: ist::at(today, 8, 30),
        name: name.into(),
    };
    let day = |days: i32| today.saturating_add(days.days()).strftime("%d-%m-%Y").to_string();
    let site = "https://www.nseindia.com/api";
    let actions = format!(
        "{site}/corporates-corporateActions?index=equities&from_date={}&to_date={}",
        day(-ACTIONS_BEFORE),
        day(ACTIONS_AFTER)
    );
    vec![
        api(Input::Holidays, "holidays-downloaded.json", format!("{site}/holiday-master?type=trading")),
        api(Input::CompanyActions, "company-actions-downloaded.json", actions),
    ]
}

/// What `day` needs, whether it can be there already or not.
pub fn files(calendar: &Calendar, day: Date) -> Vec<Wanted> {
    let open = Segment::ALL.into_iter().filter_map(|segment| Some((segment, calendar.hours(segment, day)?.close)));
    open.flat_map(|(segment, close)| {
        let before = calendar.previous_trading_day(segment, day);
        let of = Of { day, before, close };
        match segment {
            Segment::NseCash => of.nse_cash(),
            Segment::NseFo => of.nse_fo(),
            Segment::NseCurrency => of.nse_currency(),
            Segment::BseCash => of.bse_cash(),
            Segment::BseFo => of.bse_fo(),
            Segment::Mcx => of.mcx(),
        }
    })
    .collect()
}

/// A day of a segment and the trading day before it.
#[derive(Clone, Copy)]
struct Of {
    day: Date,
    before: Date,
    /// When the day is over.
    close: Timestamp,
}

fn dmy(date: Date) -> String {
    date.strftime("%d%m%Y").to_string()
}

fn ymd(date: Date) -> String {
    date.strftime("%Y%m%d").to_string()
}

fn margin(kind: FileKind, edition: u8) -> Input {
    Input::Margin(DayFile { kind, edition })
}

impl Of {
    /// A file that comes out on the evening before and has `dated` in its name.
    fn evening(self, input: Input, dated: Date, (hour, minute): (i8, i8), url: String) -> Wanted {
        let name = url.rsplit('/').next().unwrap_or_default().to_string();
        Wanted {
            input,
            day: Some(self.day),
            source: Source::Web(url),
            dates: (dated, dated),
            from: ist::at(self.before, hour, minute),
            until: None,
            by: ist::at(self.day, 8, 30),
            name,
        }
    }

    /// One that comes out on the day itself.
    fn at(self, input: Input, (hour, minute): (i8, i8), url: String) -> Wanted {
        let out = ist::at(self.day, hour, minute);
        let wanted = self.evening(input, self.day, (0, 0), url);
        Wanted { from: out - SignedDuration::from_mins(10), by: out + LATE, ..wanted }
    }

    fn closing_prices(self, segment: Segment, url: String) -> Wanted {
        self.evening(Input::ClosingPrices(segment), self.before, (16, 0), url)
    }

    /// From NSE's site for members, on the evening before.
    fn for_members(self, kind: FileKind, segment: &'static str, folder: &'static str, file: String) -> Wanted {
        let source = Source::NseMembers { segment, folder, file: file.clone() };
        Wanted { source, name: file, ..self.evening(margin(kind, 0), self.day, (18, 0), String::new()) }
    }

    fn nse_cash(self) -> Vec<Wanted> {
        let (before, day) = (self.before, self.day);
        let rates = |edition: u8| format!("{NSE}/archives/nsccl/var/C_VAR1_{}_{edition}.DAT", dmy(day));
        let kind = |edition| margin(FileKind::CashRates, edition);
        let mut out = vec![
            self.evening(
                Input::Contracts(Segment::NseCash),
                before,
                (18, 0),
                format!("{NSE}/content/cm/NSE_CM_security_{}.csv.gz", dmy(before)),
            ),
            self.closing_prices(
                Segment::NseCash,
                format!("{NSE}/content/cm/BhavCopy_NSE_CM_0_0_0_{}_F_0000.csv.zip", ymd(before)),
            ),
            self.evening(kind(1), day, (18, 0), rates(1)),
        ];
        out.extend(EDITIONS.map(|(n, hour, minute)| self.at(kind(n), (hour, minute), rates(n))));
        out.push(self.at(kind(6), AFTER_CLOSE, rates(6)));
        out
    }

    fn nse_fo(self) -> Vec<Wanted> {
        let (before, day) = (self.before, self.day);
        let evening = |input, dated, url| self.evening(input, dated, (17, 0), url);
        let mut out = vec![
            evening(
                Input::Contracts(Segment::NseFo),
                before,
                format!("{NSE}/content/fo/NSE_FO_contract_{}.csv.gz", dmy(before)),
            ),
            self.closing_prices(
                Segment::NseFo,
                format!("{NSE}/content/fo/BhavCopy_NSE_FO_0_0_0_{}_F_0000.csv.zip", ymd(before)),
            ),
            evening(
                Input::IndexCloses(Exchange::Nse),
                before,
                format!("{NSE}/content/indices/ind_close_all_{}.csv", dmy(before)),
            ),
            evening(Input::BanList, day, format!("{NSE}/archives/fo/sec_ban/fo_secban_{}.csv", dmy(day))),
            evening(Input::OpenInterest, before, format!("{NSE}/archives/nsccl/mwpl/combineoi_{}.zip", dmy(before))),
            evening(Input::Volatility, before, format!("{NSE}/archives/nsccl/volt/FOVOLT_{}.csv", dmy(before))),
            evening(margin(FileKind::ShareExposure, 0), day, format!("{NSE}/archives/exp_lim/ael_{}.csv", dmy(day))),
            self.for_members(
                FileKind::OptionExposure,
                "FO",
                "/Limit Files",
                format!("F_AEL_OPT_CONTRACTS_{}.csv", dmy(day)),
            ),
        ];
        out.extend(self.span(Segment::NseFo, "archives/nsccl/span/nsccl", &EDITIONS));
        out
    }

    fn nse_currency(self) -> Vec<Wanted> {
        let before = self.before;
        let mut out = vec![
            self.evening(
                Input::Contracts(Segment::NseCurrency),
                before,
                (18, 0),
                format!("{NSE}/content/cd/NSE_CD_contract_{}.csv.gz", dmy(before)),
            ),
            Wanted {
                // currencies trade until 17:00
                from: ist::at(before, 18, 0),
                ..self.closing_prices(
                    Segment::NseCurrency,
                    format!("{NSE}/archives/cd/bhav/BhavCopy_NSE_CD_0_0_0_{}_F_0000.csv.zip", ymd(before)),
                )
            },
            self.for_members(FileKind::CurrencyExposure, "CD", "/Parameter", format!("CDSael_{}.csv", dmy(self.day))),
        ];
        let editions: Vec<_> = EDITIONS.into_iter().chain([LAST_OF_CURRENCIES]).collect();
        out.extend(self.span(Segment::NseCurrency, "archives/cd/span/nsccl_x", &editions));
        out
    }

    /// NSE's SPAN files: the first of the day, those during it, and the one after the close.
    fn span(self, segment: Segment, path: &str, editions: &[(u8, i8, i8)]) -> Vec<Wanted> {
        let url = |version: &str| format!("{NSE}/{path}.{}.{version}.zip", ymd(self.day));
        let kind = |edition| margin(FileKind::Span(segment), edition);
        let during =
            editions.iter().map(|(n, hour, minute)| self.at(kind(*n), (*hour, *minute), url(&format!("i{n}"))));
        let mut out = vec![self.evening(kind(1), self.day, (18, 0), url("i1"))];
        out.extend(during);
        out.push(self.at(Input::Margin(DayFile::after_close(FileKind::Span(segment))), AFTER_CLOSE, url("s")));
        out
    }

    fn bse_cash(self) -> Vec<Wanted> {
        let prices = format!("{BSE}/download/BhavCopy/Equity/BhavCopy_BSE_CM_0_0_0_{}_F_0000.CSV", ymd(self.before));
        vec![
            self.newest(Segment::BseCash, format!("{BSE}/downloads/Help/file/SCRIP.zip")),
            self.closing_prices(Segment::BseCash, prices),
        ]
    }

    fn bse_fo(self) -> Vec<Wanted> {
        let (before, short) = (self.before, self.before.strftime("%d%m%y"));
        let prices = format!("{BSE}/download/Bhavcopy/Derivative/BhavCopy_BSE_FO_0_0_0_{}_F_0000.CSV", ymd(before));
        let cross = |kind, url| self.evening(margin(kind, 0), before, (17, 0), url);
        let span = format!("{BSE}/bsedata/Risk_Automate/SPN/BSERISK{}-00.ZIP", ymd(self.day));
        vec![
            self.newest(Segment::BseFo, format!("{BSE}/downloads1/Live_Masters_for_Equity_Derivatives.zip")),
            self.closing_prices(Segment::BseFo, prices),
            self.evening(margin(FileKind::Span(Segment::BseFo), 0), self.day, (18, 0), span),
            cross(FileKind::IndexShares, format!("{BSE}/downloads/IW_{short}.zip")),
            cross(FileKind::IndexPairs, format!("{BSE}/downloads/IB_{short}.Zip")),
        ]
    }

    /// BSE's contracts lie at an address without a date, where a newer file takes the place of the last one. It comes out
    /// on the evening before, on a day in between, or in the morning. One of the evening before the next day can carry the
    /// date of this day, and the contracts that end on it are gone from it.
    fn newest(self, segment: Segment, url: String) -> Wanted {
        Wanted {
            dates: (self.before, self.day),
            from: ist::at(self.day, 6, 0),
            until: Some(self.close),
            by: ist::at(self.day, 8, 15),
            ..self.evening(Input::Contracts(segment), self.day, (0, 0), url)
        }
    }

    fn mcx(self) -> Vec<Wanted> {
        let (before, day) = (self.before, self.day);
        let wanted = |input, dated, (date, hour, minute): (Date, i8, i8), folder: &str, file: String| Wanted {
            source: Source::McxMembers { folder: folder.into(), file: file.clone() },
            from: ist::at(date, hour, minute),
            name: file,
            ..self.evening(input, dated, (0, 0), String::new())
        };
        let rates = day.strftime("Common/Daily Margin/%Y/%B").to_string();
        vec![
            // the file has no date, and until the morning the one of the day before lies there
            Wanted {
                until: Some(self.close),
                ..wanted(
                    Input::Contracts(Segment::Mcx),
                    day,
                    (day, 7, 0),
                    "Common/Contract Master/CTCLContractMaster",
                    "MCXScrips.bcp".into(),
                )
            },
            wanted(
                Input::ClosingPrices(Segment::Mcx),
                before,
                (before, 23, 45),
                "Common",
                format!("Bhavcopy_MCX_CO_0_0_0_{}_F_0000.csv", ymd(before)),
            ),
            wanted(
                Input::IndexCloses(Exchange::Mcx),
                before,
                (before, 23, 45),
                "Common",
                format!("DailyIndexFile{}.csv", dmy(before)),
            ),
            wanted(
                margin(FileKind::CommodityRates, 0),
                day,
                (day, 6, 0),
                &rates,
                format!("Margin Detail Report {}.csv", ymd(day)),
            ),
            wanted(
                margin(FileKind::Span(Segment::Mcx), 1),
                day,
                (day, 6, 0),
                "Common/RPFFile",
                format!("MCXRPF-{}*.spn", ymd(day)),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Closure, Holiday};

    use super::*;

    const MONDAY: Date = date(2026, 12, 28);
    const TUESDAY: Date = date(2026, 12, 29);

    fn one(calendar: &Calendar, day: Date, name: &str) -> Wanted {
        files(calendar, day).into_iter().find(|w| w.name == name).unwrap_or_else(|| panic!("{name}"))
    }

    #[test]
    fn r24_every_file_has_its_hours_and_nothing_is_wanted_before_it_can_be_there() {
        let calendar = Calendar::default();
        for (name, from, by) in [
            ("NSE_FO_contract_28122026.csv.gz", ist::at(MONDAY, 17, 0), ist::at(TUESDAY, 8, 30)),
            ("BhavCopy_NSE_FO_0_0_0_20261228_F_0000.csv.zip", ist::at(MONDAY, 16, 0), ist::at(TUESDAY, 8, 30)),
            ("fo_secban_29122026.csv", ist::at(MONDAY, 17, 0), ist::at(TUESDAY, 8, 30)),
            ("nsccl.20261229.i1.zip", ist::at(MONDAY, 18, 0), ist::at(TUESDAY, 8, 30)),
            ("nsccl.20261229.i3.zip", ist::at(TUESDAY, 12, 20), ist::at(TUESDAY, 13, 30)),
            ("SCRIP.zip", ist::at(TUESDAY, 6, 0), ist::at(TUESDAY, 8, 15)),
            ("Bhavcopy_MCX_CO_0_0_0_20261228_F_0000.csv", ist::at(MONDAY, 23, 45), ist::at(TUESDAY, 8, 30)),
        ] {
            let wanted = one(&calendar, TUESDAY, name);
            assert_eq!((wanted.from, wanted.by), (from, by), "{name}");
            assert_eq!(wanted.day, Some(TUESDAY));
        }
        for wanted in files(&calendar, TUESDAY).iter().chain(&lists(TUESDAY)) {
            assert!(wanted.from < wanted.by, "{wanted:?}");
            assert!(wanted.every() <= SignedDuration::from_mins(10), "{wanted:?}");
        }
    }

    /// Otherwise a file would be stored and never loaded, and asked for again and again.
    #[test]
    fn every_name_is_one_that_the_loader_knows() {
        for wanted in files(&Calendar::default(), TUESDAY).iter().chain(&lists(TUESDAY)) {
            // what is in an archive has a name of its own
            let name = wanted.name.trim_end_matches(".gz").replace('*', "-01");
            if name.to_lowercase().ends_with(".zip") {
                continue;
            }
            let (input, date) = crate::domain::input::recognise(&name).unwrap_or_else(|| panic!("{name}"));
            assert_eq!(input, wanted.input, "{name}");
            assert!(wanted.takes(date), "{name}");
        }
    }

    #[test]
    fn a_segment_that_is_closed_wants_nothing_and_each_looks_back_to_its_own_day_before() {
        let closed = |segment| Holiday { segment, date: MONDAY, closure: Closure::Full, occasion: "x".into() };
        let calendar = Calendar::new([Segment::NseCash, Segment::NseFo, Segment::BseCash, Segment::BseFo].map(closed));
        assert!(files(&calendar, MONDAY).iter().all(|w| match &w.source {
            Source::Web(url) => url.contains("/cd/"),
            Source::NseMembers { segment, .. } => *segment == "CD",
            Source::McxMembers { .. } => true,
        }));
        // shares did not trade on Monday, so the files of Tuesday are from Friday's evening on
        assert_eq!(one(&calendar, TUESDAY, "NSE_FO_contract_25122026.csv.gz").from, ist::at(date(2026, 12, 25), 17, 0));
        assert_eq!(one(&calendar, TUESDAY, "NSE_CD_contract_28122026.csv.gz").from, ist::at(MONDAY, 18, 0));
    }

    #[test]
    fn r24_contracts_without_the_day_in_their_name_are_asked_for_until_the_close() {
        let calendar = Calendar::default();
        for (name, until) in [
            ("SCRIP.zip", Some(ist::at(TUESDAY, 15, 30))),
            ("Live_Masters_for_Equity_Derivatives.zip", Some(ist::at(TUESDAY, 15, 45))),
            ("MCXScrips.bcp", Some(ist::at(TUESDAY, 23, 55))),
            ("NSE_FO_contract_28122026.csv.gz", None),
            ("nsccl.20261229.s.zip", None),
        ] {
            assert_eq!(one(&calendar, TUESDAY, name).until, until, "{name}");
        }
    }

    fn kept(name: &str, date: Option<Date>, said: Option<Said>) -> Kept {
        Kept { name: name.into(), date, by_hand: false, said }
    }

    #[test]
    fn r24_yesterdays_file_is_asked_for_again_until_the_one_of_the_day_comes() {
        let calendar = Calendar::default();
        let bse = one(&calendar, TUESDAY, "SCRIP.zip");
        let of = |date, said| kept("x", Some(date), said);
        assert!(bse.is_done_with(&of(TUESDAY, None), bse.from));
        assert!(!bse.is_done_with(&of(TUESDAY, Some(Said::Refused)), bse.by));
        for said in [None, Some(Said::Old), Some(Said::Unsure), Some(Said::New), Some(Said::Refused)] {
            assert!(!bse.is_done_with(&of(MONDAY, said), bse.by), "{said:?}");
        }
        assert!(bse.takes(Some(MONDAY)) && !bse.takes(Some(date(2026, 12, 25))));

        let mcx = one(&calendar, TUESDAY, "MCXScrips.bcp");
        for (said, is_done) in [
            (None, false),
            (Some(Said::Old), false),
            (Some(Said::Unsure), false),
            (Some(Said::Refused), false),
            (Some(Said::New), true),
        ] {
            let file = kept("x", None, said);
            assert_eq!(mcx.is_done_with(&file, mcx.by), is_done, "{said:?}");
            assert!(!mcx.is_done_with(&file, mcx.by - SignedDuration::from_mins(1)), "{said:?}, and it is not due yet");
        }
        assert!(mcx.is_done_with(&Kept { by_hand: true, ..kept("x", None, None) }, mcx.from), "somebody put it there");
    }

    #[test]
    fn r24_a_refused_file_counts_until_another_of_its_name_has_come() {
        let mut span = Missing {
            wanted: one(&Calendar::default(), TUESDAY, "MCXRPF-20261229*.spn"),
            kept: vec![kept("a", Some(TUESDAY), Some(Said::New)), kept("b", Some(TUESDAY), Some(Said::Refused))],
            broken: BTreeMap::new(),
        };
        assert!(span.has("a") && !span.has("b") && !span.has("c"));
        assert_eq!(span.refused().collect::<Vec<_>>(), ["b"]);
        assert_eq!((span.in_use(), span.newest()), (Some("a"), Some("b")));
        // the refused one is still in the folder for people
        span.kept.push(kept("b", Some(TUESDAY), None));
        assert!(span.has("b") && span.refused().next().is_none());
    }

    #[test]
    fn r26_mcx_is_never_asked_on_its_website_which_keeps_programs_out() {
        let all = files(&Calendar::default(), TUESDAY);
        let of_mcx = |w: &&Wanted| matches!(w.source, Source::McxMembers { .. });
        assert_eq!(all.iter().filter(of_mcx).count(), 5);
        for file in &all {
            if let Source::Web(url) = &file.source {
                assert!(url.starts_with(NSE) || url.starts_with(BSE), "{url}");
            }
        }
    }

    #[test]
    fn addresses_are_written_the_way_the_exchanges_write_them() {
        let all = files(&Calendar::default(), TUESDAY);
        let web = |ending: &str| all.iter().any(|w| matches!(&w.source, Source::Web(url) if url.ends_with(ending)));
        for ending in [
            "/content/cm/NSE_CM_security_28122026.csv.gz",
            "/archives/nsccl/span/nsccl.20261229.s.zip",
            "/archives/cd/span/nsccl_x.20261229.i6.zip",
            "/archives/nsccl/var/C_VAR1_29122026_1.DAT",
            "/downloads/IB_281226.Zip",
            "/SPN/BSERISK20261229-00.ZIP",
        ] {
            assert!(web(ending), "{ending}");
        }
        let rates = one(&Calendar::default(), TUESDAY, "Margin Detail Report 20261229.csv");
        let folder = "Common/Daily Margin/2026/December".to_string();
        assert_eq!(rates.source, Source::McxMembers { folder, file: rates.name.clone() });
        let Source::Web(actions) = lists(TUESDAY).remove(1).source else { panic!() };
        assert!(actions.ends_with("from_date=22-12-2026&to_date=28-01-2027"), "{actions}");
    }
}
