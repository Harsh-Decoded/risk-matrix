//! The figures that a rule can look at.

/// Whose figure it is. A rule on a part looks at each of them by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    Client,
    /// All options of a client, and so on.
    Options,
    Futures,
    Shares,
    /// What a client has in one segment.
    Segment,
    Underlying,
    Position,
}

impl Part {
    pub const ALL: [Self; 7] =
        [Self::Client, Self::Options, Self::Futures, Self::Shares, Self::Segment, Self::Underlying, Self::Position];

    /// What stands before the figure in the desk's list.
    fn code(self) -> &'static str {
        match self {
            Self::Client => "",
            Self::Options => "options_",
            Self::Futures => "futures_",
            Self::Shares => "shares_",
            Self::Segment => "segment_",
            Self::Underlying => "underlying_",
            Self::Position => "position_",
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Self::Client => "",
            Self::Options => " of all options",
            Self::Futures => " of all futures",
            Self::Shares => " of all shares",
            Self::Segment => " in one segment",
            Self::Underlying => " in one underlying",
            Self::Position => " in one contract",
        }
    }
}

/// What a figure is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counted {
    Rupees,
    Percent,
    Number,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Measure {
    Mtm,
    TradesMtm,
    GrossExposure,
    NetExposure,
    Cost,
    Bought,
    Sold,
    Turnover,
    MtmPercent,
    LossPercent,
    Margin,
    MarginPercent,
    MarginAvailable,
    PeakMargin,
    PeakShortfall,
    Quantity,
    Delta,
    OpenInterest,
    OpenInterestPercent,
    DeltaOpenInterest,
    DeltaOpenInterestPercent,
}

impl Measure {
    const ALL: [Self; 21] = [
        Self::Mtm,
        Self::TradesMtm,
        Self::GrossExposure,
        Self::NetExposure,
        Self::Cost,
        Self::Bought,
        Self::Sold,
        Self::Turnover,
        Self::MtmPercent,
        Self::LossPercent,
        Self::Margin,
        Self::MarginPercent,
        Self::MarginAvailable,
        Self::PeakMargin,
        Self::PeakShortfall,
        Self::Quantity,
        Self::Delta,
        Self::OpenInterest,
        Self::OpenInterestPercent,
        Self::DeltaOpenInterest,
        Self::DeltaOpenInterestPercent,
    ];

    fn code(self) -> &'static str {
        match self {
            Self::Mtm => "mtm",
            Self::TradesMtm => "trades_mtm",
            Self::GrossExposure => "gross_exposure",
            Self::NetExposure => "net_exposure",
            Self::Cost => "cost",
            Self::Bought => "bought",
            Self::Sold => "sold",
            Self::Turnover => "turnover",
            Self::MtmPercent => "mtm_percent",
            Self::LossPercent => "loss_percent",
            Self::Margin => "margin",
            Self::MarginPercent => "margin_percent",
            Self::MarginAvailable => "margin_available",
            Self::PeakMargin => "peak_margin",
            Self::PeakShortfall => "peak_shortfall",
            Self::Quantity => "quantity",
            Self::Delta => "delta",
            Self::OpenInterest => "open_interest",
            Self::OpenInterestPercent => "open_interest_percent",
            Self::DeltaOpenInterest => "delta_open_interest",
            Self::DeltaOpenInterestPercent => "delta_open_interest_percent",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Mtm => "MTM",
            Self::TradesMtm => "MTM of today's trades",
            Self::GrossExposure => "gross exposure",
            Self::NetExposure => "net exposure",
            Self::Cost => "cost",
            Self::Bought => "bought today",
            Self::Sold => "sold today",
            Self::Turnover => "turnover",
            Self::MtmPercent => "MTM of the funds",
            Self::LossPercent => "loss of the funds",
            Self::Margin => "margin",
            Self::MarginPercent => "share of the margin",
            Self::MarginAvailable => "funds left after the margin",
            Self::PeakMargin => "peak margin",
            Self::PeakShortfall => "peak margin beyond the funds",
            Self::Quantity => "quantity",
            Self::Delta => "delta",
            Self::OpenInterest => "open interest",
            Self::OpenInterestPercent => "open interest of the market-wide limit",
            Self::DeltaOpenInterest => "delta open interest",
            Self::DeltaOpenInterestPercent => "delta open interest of the market-wide limit",
        }
    }

    pub fn counted(self) -> Counted {
        match self {
            Self::MtmPercent
            | Self::LossPercent
            | Self::MarginPercent
            | Self::OpenInterestPercent
            | Self::DeltaOpenInterestPercent => Counted::Percent,
            Self::Quantity | Self::Delta | Self::OpenInterest | Self::DeltaOpenInterest => Counted::Number,
            _ => Counted::Rupees,
        }
    }

    /// Whether it is one of the figures in rupees that every part of the positions has.
    pub fn is_money(self) -> bool {
        self <= Self::Turnover
    }

    fn is_of(self, part: Part) -> bool {
        use Part::{Client, Position, Segment, Underlying};
        match self {
            of if of.is_money() => true,
            Self::MtmPercent | Self::LossPercent => matches!(part, Client | Segment),
            Self::Margin | Self::MarginPercent => matches!(part, Client | Underlying),
            Self::MarginAvailable | Self::PeakMargin | Self::PeakShortfall => part == Client,
            Self::Quantity => part == Position,
            Self::Delta => matches!(part, Underlying | Position),
            _ => part == Underlying,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Figure {
    pub part: Part,
    pub measure: Measure,
}

impl Figure {
    pub fn all() -> impl Iterator<Item = Self> {
        let of_part =
            |part| Measure::ALL.into_iter().filter(move |m| m.is_of(part)).map(move |measure| (part, measure));
        Part::ALL.into_iter().flat_map(of_part).map(|(part, measure)| Self { part, measure })
    }

    /// Used in the desk's list and in the database.
    pub fn code(self) -> String {
        format!("{}{}", self.part.code(), self.measure.code())
    }

    pub fn from_code(code: &str) -> Option<Self> {
        Self::all().find(|f| f.code() == code)
    }

    /// For the desk, such as `MTM in one segment`.
    pub fn name(self) -> String {
        format!("{}{}", self.title(), self.part.in_words())
    }

    /// The same without the part.
    pub fn title(self) -> &'static str {
        match (self.part, self.measure) {
            (Part::Client, Measure::MarginPercent) => "margin of the funds",
            (_, measure) => measure.name(),
        }
    }

    /// Whether it cannot be told without the client's funds.
    pub fn needs_funds(self) -> bool {
        match self.measure {
            Measure::MtmPercent | Measure::LossPercent | Measure::MarginAvailable | Measure::PeakShortfall => true,
            Measure::MarginPercent => self.part == Part::Client,
            _ => false,
        }
    }

    pub fn needs_delta_open_interest(self) -> bool {
        matches!(self.measure, Measure::DeltaOpenInterest | Measure::DeltaOpenInterestPercent)
    }

    pub fn needs_market_wide_limits(self) -> bool {
        matches!(self.measure, Measure::OpenInterestPercent | Measure::DeltaOpenInterestPercent)
    }

    /// One sentence for the desk.
    pub fn stands_for(self) -> &'static str {
        match self.measure {
            Measure::Mtm => "What was gained today, below zero for a loss.",
            Measure::TradesMtm => "What today's trades alone gained, below zero for a loss.",
            Measure::GrossExposure => "What the positions are worth, bought and sold added up.",
            Measure::NetExposure => "What the positions are worth, those sold below zero.",
            Measure::Cost => "What the open positions cost, below zero when more came in than was paid.",
            Measure::Bought => "What was paid in today's trades.",
            Measure::Sold => "What came in with today's trades.",
            Measure::Turnover => "Bought and sold today, added up.",
            Measure::MtmPercent => "Today's MTM in % of the client's funds.",
            Measure::LossPercent => "Today's loss in % of the client's funds, zero with a gain.",
            Measure::Margin => "The margin needed now.",
            Measure::MarginPercent if self.part == Part::Client => "The margin needed now in % of the client's funds.",
            Measure::MarginPercent => {
                "The margin of one underlying in % of what all underlyings of the client need. It is 100 % with only one."
            }
            Measure::MarginAvailable => {
                "The client's funds less the margin needed now, below zero when they do not suffice."
            }
            Measure::PeakMargin => "The highest margin of the day.",
            Measure::PeakShortfall => "By how much the highest margin of the day was more than the client's funds.",
            Measure::Quantity => "The open quantity as the exchange counts it, below zero when sold.",
            Measure::Delta => "The delta in units of the underlying, below zero when it gains with falling prices.",
            Measure::OpenInterest => "The open quantities of all futures and options added up.",
            Measure::OpenInterestPercent => "The same in % of what the exchange allows the whole market to hold.",
            Measure::DeltaOpenInterest => "The exchange's own count of what is open, as futures, below zero when sold.",
            Measure::DeltaOpenInterestPercent => {
                "The same in % of what the exchange allows the whole market to hold, whether it is bought or sold."
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn r28_every_figure_has_a_code_of_its_own_and_reads_back() {
        let all: Vec<Figure> = Figure::all().collect();
        let codes: HashSet<String> = all.iter().map(|f| f.code()).collect();
        assert_eq!(codes.len(), all.len());
        assert!(all.iter().all(|f| Figure::from_code(&f.code()) == Some(*f)));
        for code in ["mtm", "loss_percent", "segment_mtm", "options_cost", "underlying_delta", "position_quantity"] {
            assert!(codes.contains(code), "{code}");
        }
        for code in ["position_margin", "delta", "segment_quantity", "", "segment_"] {
            assert_eq!(Figure::from_code(code), None, "{code}");
        }
    }

    #[test]
    fn a_name_says_whose_figure_it_is() {
        let name = |code| Figure::from_code(code).unwrap().name();
        assert_eq!(name("mtm"), "MTM");
        assert_eq!(name("segment_loss_percent"), "loss of the funds in one segment");
        assert_eq!(name("margin_percent"), "margin of the funds");
        assert_eq!(name("underlying_margin_percent"), "share of the margin in one underlying");
    }
}
