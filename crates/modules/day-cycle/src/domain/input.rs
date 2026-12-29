//! What a trading day is loaded from, and how the exchanges name the files.

use jiff::civil::Date;
use kernel::{Exchange, Segment};
use limits::Member;
use margin::DayFile;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Input {
    Holidays,
    /// Trading on days that would be closed, or at other hours.
    SpecialSessions,
    /// Bonus, split, rights, dividends.
    CompanyActions,
    BrokerAccounts,
    Clients,
    OtherNames,
    Limits,
    /// What the desk allows in the options of an index.
    IndexLimits,
    /// What the desk wants to hear of besides the limits.
    Rules,
    /// What the clients have with the broker.
    Funds,
    /// The exchange's stocks in the ban period.
    BanList,
    /// Stocks that the desk bans by itself.
    OwnBans,
    /// Of every stock with futures and options.
    OpenInterest,
    /// Of every client, as a member gets it from the clearing corporation.
    DeltaOpenInterest(Member),
    /// Of each index, for the deltas of its options.
    Volatility,
    Contracts(Segment),
    ClosingPrices(Segment),
    IndexCloses(Exchange),
    /// The broker's file, under the name that the desk's settings give.
    Opening,
    Margin(DayFile),
}

/// See `Input::is_standing`.
pub const STANDING: [Input; 10] = {
    use Input::*;
    [
        Holidays,
        SpecialSessions,
        CompanyActions,
        BrokerAccounts,
        Clients,
        OtherNames,
        Limits,
        IndexLimits,
        Rules,
        OwnBans,
    ]
};

impl Input {
    /// Kept in the database with every file that was loaded.
    pub fn code(self) -> String {
        match self {
            Self::Holidays => "holidays".into(),
            Self::SpecialSessions => "special sessions".into(),
            Self::CompanyActions => "company actions".into(),
            Self::BrokerAccounts => "broker accounts".into(),
            Self::Clients => "clients".into(),
            Self::OtherNames => "other names".into(),
            Self::Limits => "limits".into(),
            Self::IndexLimits => "index limits".into(),
            Self::Rules => "rules".into(),
            Self::Funds => "funds".into(),
            Self::BanList => "ban list".into(),
            Self::OwnBans => "own bans".into(),
            Self::OpenInterest => "open interest".into(),
            Self::DeltaOpenInterest(m) => format!("delta open interest {}", m.code()),
            Self::Volatility => "volatility".into(),
            Self::Contracts(s) => format!("contracts {}", s.code()),
            Self::ClosingPrices(s) => format!("closing prices {}", s.code()),
            Self::IndexCloses(e) => format!("index closes {}", e.code()),
            Self::Opening => "opening positions".into(),
            Self::Margin(f) => format!("margin {}", f.kind.code()),
        }
    }

    pub fn label(self) -> String {
        match self {
            Self::Holidays => "Holidays".into(),
            Self::SpecialSessions => "Special trading sessions".into(),
            Self::CompanyActions => "Company actions".into(),
            Self::BrokerAccounts => "Broker accounts".into(),
            Self::Clients => "Clients".into(),
            Self::OtherNames => "Other names of contracts".into(),
            Self::Limits => "Limits".into(),
            Self::IndexLimits => "Limits on index options".into(),
            Self::Rules => "Rules of the desk".into(),
            Self::Funds => "Funds".into(),
            Self::BanList => "Stocks in the ban period".into(),
            Self::OwnBans => "Stocks banned by the desk".into(),
            Self::OpenInterest => "Market open interest".into(),
            Self::DeltaOpenInterest(m) => format!("Delta OI, {} member", m.code()),
            Self::Volatility => "Volatility of the indices".into(),
            Self::Contracts(s) => format!("{s} contracts"),
            Self::ClosingPrices(s) => format!("{s} closing prices"),
            Self::IndexCloses(e) => format!("{} index closing values", e.code()),
            Self::Opening => "Opening positions".into(),
            Self::Margin(f) => f.kind.label(),
        }
    }

    /// Lists that hold until a newer one comes. They lie next to the folders of the days and not in them.
    pub fn is_standing(self) -> bool {
        STANDING.contains(&self)
    }

    /// Whether one line that cannot be read stops the whole file. A client whose limit is left out would have none.
    pub fn needs_every_line(self) -> bool {
        self == Self::Limits
    }

    /// Whether a short file is as good as a long one. Companies do most in the months of their results, and a person may
    /// ask for a few days only.
    pub fn differs_in_length(self) -> bool {
        self == Self::CompanyActions
    }

    /// Whether several files of this kind are in use beside each other. Their names tell them apart.
    pub fn has_several(self) -> bool {
        self.is_standing() || matches!(self, Self::Margin(_))
    }

    /// The dates a file can be for, first and last. `previous` is the trading day before.
    pub fn dates(self, day: Date, previous: Date) -> (Date, Date) {
        match self {
            // made after the close, for the trading day after: the contracts that end on that day are gone from it
            Self::Contracts(Segment::NseCash | Segment::NseFo | Segment::NseCurrency) => {
                (previous, day.yesterday().unwrap_or(previous))
            }
            // the other exchanges make them on the evening before or in the early morning
            Self::Contracts(_) => (previous, day),
            Self::Opening | Self::Funds | Self::BanList => (day, day),
            // the clearing corporation counts at the end of a day, and can do so during the day too
            Self::DeltaOpenInterest(_) => (previous, day),
            // until the day has its own, the last ones of the trading day before are in use
            Self::Margin(_) => (previous, day),
            _ => (previous, previous),
        }
    }
}

/// Whether day, month and year stand in this or in the opposite order.
#[derive(Clone, Copy)]
enum Order {
    DayFirst,
    YearFirst,
}

/// What stands before and after the date in a file's name, in small letters.
const DATED: [(&str, &str, Order, Input); 16] = {
    use Order::{DayFirst, YearFirst};
    use Segment::*;
    [
        ("nse_cm_security_", ".csv", DayFirst, Input::Contracts(NseCash)),
        ("nse_fo_contract_", ".csv", DayFirst, Input::Contracts(NseFo)),
        ("nse_cd_contract_", ".csv", DayFirst, Input::Contracts(NseCurrency)),
        ("bse_eq_scrip_", ".csv", DayFirst, Input::Contracts(BseCash)),
        ("bse_eqd_contract_", ".csv", DayFirst, Input::Contracts(BseFo)),
        ("bhavcopy_nse_cm_0_0_0_", "_f_0000.csv", YearFirst, Input::ClosingPrices(NseCash)),
        ("bhavcopy_nse_fo_0_0_0_", "_f_0000.csv", YearFirst, Input::ClosingPrices(NseFo)),
        ("bhavcopy_nse_cd_0_0_0_", "_f_0000.csv", YearFirst, Input::ClosingPrices(NseCurrency)),
        ("bhavcopy_bse_cm_0_0_0_", "_f_0000.csv", YearFirst, Input::ClosingPrices(BseCash)),
        ("bhavcopy_bse_fo_0_0_0_", "_f_0000.csv", YearFirst, Input::ClosingPrices(BseFo)),
        ("bhavcopy_mcx_co_0_0_0_", "_f_0000.csv", YearFirst, Input::ClosingPrices(Mcx)),
        ("ind_close_all_", ".csv", DayFirst, Input::IndexCloses(Exchange::Nse)),
        ("dailyindexfile", ".csv", DayFirst, Input::IndexCloses(Exchange::Mcx)),
        ("fo_secban_", ".csv", DayFirst, Input::BanList),
        ("combineoi_", ".csv", DayFirst, Input::OpenInterest),
        ("fovolt_", ".csv", DayFirst, Input::Volatility),
    ]
};

/// What a file is by its name, and the date in it. MCX's contract file and the lists of the desk have no date.
pub fn recognise(file_name: &str) -> Option<(Input, Option<Date>)> {
    let name = file_name.to_lowercase();
    match name.as_str() {
        "mcxscrips.bcp" => return Some((Input::Contracts(Segment::Mcx), None)),
        "broker-accounts.csv" => return Some((Input::BrokerAccounts, None)),
        "clients.csv" => return Some((Input::Clients, None)),
        "other-names.csv" => return Some((Input::OtherNames, None)),
        "limits.csv" => return Some((Input::Limits, None)),
        "index-limits.csv" => return Some((Input::IndexLimits, None)),
        "rules.csv" => return Some((Input::Rules, None)),
        "funds.csv" => return Some((Input::Funds, None)),
        "own-bans.csv" => return Some((Input::OwnBans, None)),
        "special-sessions.csv" => return Some((Input::SpecialSessions, None)),
        n if n.starts_with("holidays") && n.ends_with(".json") => return Some((Input::Holidays, None)),
        // the name that NSE's website gives has the first and the last date in it
        n if n.starts_with("cf-ca-equities") && n.ends_with(".csv") => return Some((Input::CompanyActions, None)),
        n if n.starts_with("company-actions") && n.ends_with(".json") => return Some((Input::CompanyActions, None)),
        _ => {}
    }
    if let Some((file, date)) = margin::recognise(&name) {
        return Some((Input::Margin(file), Some(date)));
    }
    for (before, member) in [("f_cm_deloi_", Member::Clearing), ("f_tm_deloi_", Member::Trading)] {
        if let Some(rest) = name.strip_prefix(before).and_then(|n| n.strip_suffix(".csv")) {
            // the member's number can stand before the date
            let digits = rest.rsplit('_').next().unwrap_or(rest);
            return Some((Input::DeltaOpenInterest(member), Some(read_date(digits, Order::DayFirst)?)));
        }
    }
    DATED.iter().find_map(|(before, after, order, input)| {
        let digits = name.strip_prefix(before)?.strip_suffix(after)?;
        Some((*input, Some(read_date(digits, *order)?)))
    })
}

fn read_date(digits: &str, order: Order) -> Option<Date> {
    if digits.len() != 8 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (year, month, day) = match order {
        Order::DayFirst => (&digits[4..], &digits[2..4], &digits[..2]),
        Order::YearFirst => (&digits[..4], &digits[4..6], &digits[6..]),
    };
    Date::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn files_are_known_by_the_names_the_exchanges_give_them() {
        let day = Some(date(2026, 12, 29));
        for (name, input, date) in [
            ("NSE_CM_security_29122026.csv", Input::Contracts(Segment::NseCash), day),
            ("NSE_CD_contract_29122026.csv", Input::Contracts(Segment::NseCurrency), day),
            ("BSE_EQD_CONTRACT_29122026.csv", Input::Contracts(Segment::BseFo), day),
            ("BhavCopy_BSE_CM_0_0_0_20261229_F_0000.CSV", Input::ClosingPrices(Segment::BseCash), day),
            ("DailyIndexFile29122026.csv", Input::IndexCloses(Exchange::Mcx), day),
            ("MCXScrips.bcp", Input::Contracts(Segment::Mcx), None),
            ("holidays-2027.json", Input::Holidays, None),
            ("CF-CA-equities-01-12-2026-to-28-02-2027.csv", Input::CompanyActions, None),
            ("company-actions-20261229.json", Input::CompanyActions, None),
            ("limits.csv", Input::Limits, None),
            ("Funds.csv", Input::Funds, None),
            ("fo_secban_29122026.csv", Input::BanList, day),
            ("combineoi_29122026.csv", Input::OpenInterest, day),
            ("own-bans.csv", Input::OwnBans, None),
            ("special-sessions.csv", Input::SpecialSessions, None),
            ("index-limits.csv", Input::IndexLimits, None),
            ("rules.csv", Input::Rules, None),
            ("FOVOLT_29122026.csv", Input::Volatility, day),
            ("F_CM_DELOI_29122026.csv", Input::DeltaOpenInterest(Member::Clearing), day),
            ("F_TM_DELOI_M1234_29122026.CSV", Input::DeltaOpenInterest(Member::Trading), day),
            ("C_VAR1_29122026_2.DAT", Input::Margin(DayFile { kind: margin::FileKind::CashRates, edition: 2 }), day),
        ] {
            assert_eq!(recognise(name), Some((input, date)), "{name}");
        }
        for name in
            ["NSE_CM_security_31022026.csv", "NSE_CM_security_.csv", "clients (1).csv", "F_CM_DELOI_1.csv", "notes.txt"]
        {
            assert_eq!(recognise(name), None, "{name}");
        }
    }

    #[test]
    fn contracts_belong_to_the_day_and_closing_prices_to_the_trading_day_before() {
        let (day, before) = (date(2026, 12, 28), date(2026, 12, 24));
        assert_eq!(Input::Contracts(Segment::BseFo).dates(day, before), (before, day));
        assert_eq!(Input::ClosingPrices(Segment::NseFo).dates(day, before), (before, before));
    }

    #[test]
    fn nse_makes_the_contracts_of_a_day_before_it() {
        let (monday, thursday) = (date(2026, 12, 28), date(2026, 12, 24));
        for segment in [Segment::NseCash, Segment::NseFo, Segment::NseCurrency] {
            assert_eq!(Input::Contracts(segment).dates(monday, thursday), (thursday, date(2026, 12, 27)), "{segment}");
        }
    }

    #[test]
    fn every_segment_has_its_two_files() {
        for segment in Segment::ALL {
            let has = |input| DATED.iter().any(|d| d.3 == input) || recognise("MCXScrips.bcp").unwrap().0 == input;
            assert!(has(Input::Contracts(segment)) && has(Input::ClosingPrices(segment)), "{segment}");
        }
    }
}
