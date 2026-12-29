//! The figures of one client that the rules of the desk look at.

use std::collections::BTreeMap;
use std::sync::Arc;

use positions::{Figures, Kind, Live, Money, PositionView, Sensitivity, TotalOf, Totals};
use rust_decimal::Decimal;

use crate::application::margins::MarginsInUse;
use crate::domain::alert::{About, Reason};
use crate::domain::client::{Checked, ClientFigures, MarginInUse, OfUnderlying};
use crate::domain::open_interest::MarketWide;
use crate::domain::rule::InUse;
use crate::domain::rule::check::{Value, check};
use crate::domain::rule::figure::{Figure, Measure, Part};

/// What is known of a client who holds something or traded today.
pub struct Known<'a> {
    pub live: &'a Live,
    pub figures: &'a ClientFigures<'a>,
    /// Sorted by contract.
    pub positions: &'a [PositionView<'a>],
    pub margins: &'a MarginsInUse,
    pub market_wide: &'a MarketWide,
}

impl Known<'_> {
    pub fn check(&self, rules: &[&InUse], out: &mut Checked) {
        if self.figures.misses_positions {
            // what is missing can be all that a rule goes by, and then it has no figure to look at. The exchange's own
            // count is whole
            let is_theirs = |in_use: &InUse| in_use.rule.line.figure.needs_delta_open_interest();
            let in_doubt = rules.iter().filter(|in_use| self.positions.is_empty() || !is_theirs(in_use));
            out.unsure.extend(in_doubt.map(|in_use| Reason::Rule(in_use.rule.id)));
        }
        if self.positions.is_empty() {
            return;
        }
        for in_use in rules {
            check(&self.figures.client, &in_use.rule, self.values(in_use), |about| self.place(about), out);
        }
    }

    fn values(&self, in_use: &InUse) -> Vec<Value> {
        let figure = in_use.rule.line.figure;
        let mut values = match figure.measure {
            Measure::Margin | Measure::MarginPercent if figure.part == Part::Underlying => {
                self.of_margins(figure.measure == Measure::MarginPercent)
            }
            Measure::Margin
            | Measure::MarginPercent
            | Measure::MarginAvailable
            | Measure::PeakMargin
            | Measure::PeakShortfall => vec![self.of_margin(figure.measure)],
            Measure::Quantity => {
                let quantity = |p: &PositionView<'_>| certain(About::Contract(p.contract.id), p.holding.net().into());
                self.positions_for(in_use).map(quantity).collect()
            }
            Measure::OpenInterest => of_underlyings(&self.figures.open_interest),
            Measure::OpenInterestPercent => self.of_the_market(&self.figures.open_interest),
            Measure::DeltaOpenInterest => of_underlyings(&self.figures.delta_open_interest),
            Measure::DeltaOpenInterestPercent => self.of_the_market(&self.figures.delta_open_interest),
            _ => self.of_positions(in_use),
        };
        values.retain(|value| match value.about {
            About::Underlying(id) => in_use.looks_at(id),
            _ => true,
        });
        values
    }

    /// What follows from the positions and their prices.
    fn of_positions(&self, in_use: &InUse) -> Vec<Value> {
        let Figure { part, measure } = in_use.rule.line.figure;
        let client = || Arc::clone(&self.figures.client);
        let total = |about, of: TotalOf| {
            let sum = self.live.total(&of).map_or(Sum::NOTHING, |t| Sum::of_totals(measure, t));
            self.value(measure, about, sum)
        };
        match part {
            Part::Client => vec![total(About::Everything, TotalOf::Client(client()))],
            Part::Options => vec![total(About::Everything, TotalOf::Kind(client(), Kind::Option))],
            Part::Futures => vec![total(About::Everything, TotalOf::Kind(client(), Kind::Future))],
            Part::Shares => vec![total(About::Everything, TotalOf::Kind(client(), Kind::Share))],
            Part::Segment => {
                let segments = self.figures.segments.iter().map(|(segment, _)| *segment);
                segments.map(|s| total(About::Segment(s), TotalOf::Segment(client(), s))).collect()
            }
            Part::Underlying => {
                // adding up is faster than finding hundreds of totals by their names
                let mut sums: BTreeMap<i64, Sum> = BTreeMap::new();
                for p in self.positions_for(in_use) {
                    sums.entry(p.contract.underlying_id).or_insert(Sum::NOTHING).add(Sum::of_one(measure, p.figures));
                }
                sums.into_iter().map(|(id, sum)| self.value(measure, About::Underlying(id), sum)).collect()
            }
            Part::Position => {
                let of = |p: &PositionView<'_>| {
                    self.value(measure, About::Contract(p.contract.id), Sum::of_one(measure, p.figures))
                };
                self.positions_for(in_use).map(of).collect()
            }
        }
    }

    fn positions_for(&self, in_use: &InUse) -> impl Iterator<Item = &PositionView<'_>> {
        self.positions.iter().filter(|p| in_use.looks_at(p.contract.underlying_id))
    }

    fn value(&self, measure: Measure, about: About, sum: Sum) -> Value {
        match measure {
            Measure::MtmPercent => self.share_of_funds(about, sum.amount, sum.is_certain),
            Measure::LossPercent => self.share_of_funds(about, (-sum.amount).max(Decimal::ZERO), sum.is_certain),
            // options without a delta can be what covers the others, so the rest of them says nothing
            Measure::Delta => Value { about, amount: sum.is_certain.then_some(sum.amount), is_certain: sum.is_certain },
            _ => Value { about, amount: Some(sum.amount), is_certain: sum.is_certain },
        }
    }

    fn share_of_funds(&self, about: About, amount: Decimal, is_certain: bool) -> Value {
        let share = match self.figures.funds {
            Some(funds) => Some(Value::share(amount, funds)),
            None => amount.is_zero().then_some(Decimal::ZERO),
        };
        Value { about, amount: share, is_certain }
    }

    fn of_margin(&self, measure: Measure) -> Value {
        let about = About::Everything;
        let margin = match measure {
            Measure::PeakMargin | Measure::PeakShortfall => self.margins.peak_of(&self.figures.client, true),
            _ => self.figures.margin,
        };
        let Some(MarginInUse { total, is_complete: is_certain }) = margin else { return unknown(about) };
        let funds = self.figures.funds;
        let amount = match measure {
            Measure::MarginPercent => return self.share_of_funds(about, total, is_certain),
            Measure::MarginAvailable => funds.map(|funds| funds - total),
            Measure::PeakShortfall => funds.map(|funds| (total - funds).max(Decimal::ZERO)),
            _ => Some(total),
        };
        Value { about, amount, is_certain }
    }

    /// The margin of each underlying, or its share of the sum of them.
    fn of_margins(&self, are_shares: bool) -> Vec<Value> {
        let (Some(margins), Some(all)) = (self.margins.by_underlying(&self.figures.client), self.figures.margin) else {
            return vec![unknown(About::Everything)];
        };
        let sum: Decimal = margins.values().sum();
        let value = |(id, margin)| Value {
            about: About::Underlying(id),
            amount: Some(if are_shares { Value::share(margin, sum) } else { margin }),
            is_certain: all.is_complete,
        };
        margins.into_iter().map(value).collect()
    }

    /// In % of what the whole market may hold. An underlying that has no such limit is left out.
    fn of_the_market(&self, quantities: &[OfUnderlying<'_>]) -> Vec<Value> {
        if self.market_wide.of.is_none() {
            return quantities.first().map(|_| unknown(About::Everything)).into_iter().collect();
        }
        let share = |of: &OfUnderlying<'_>| {
            let limit = *self.market_wide.limits.get(&of.id)?;
            Some(certain(About::Underlying(of.id), Value::share(of.quantity.abs(), limit)))
        };
        quantities.iter().filter_map(share).collect()
    }

    fn place(&self, about: About) -> String {
        match about {
            About::Everything => String::new(),
            About::Segment(segment) => format!("in {segment}"),
            About::Underlying(id) => {
                let symbol = self.live.snapshot().underlyings.get(&id).map_or("?", |u| u.symbol.as_str());
                format!("in {symbol}")
            }
            About::Contract(id) => match self.positions.binary_search_by_key(&id, |p| p.contract.id) {
                Ok(at) => format!("in {} {}", self.positions[at].segment, self.positions[at].contract.identity),
                Err(_) => String::new(),
            },
        }
    }
}

/// Something that adds up over positions.
#[derive(Clone, Copy)]
struct Sum {
    amount: Decimal,
    is_certain: bool,
}

impl Sum {
    const NOTHING: Self = Self { amount: Decimal::ZERO, is_certain: true };

    fn of_totals(measure: Measure, totals: &Totals) -> Self {
        let is_certain = if measure == Measure::Delta { totals.without_greeks == 0 } else { totals.in_doubt == 0 };
        Self::new(measure, &totals.money, &totals.sensitivity, is_certain)
    }

    fn of_one(measure: Measure, figures: &Figures) -> Self {
        let is_certain = if measure == Measure::Delta { figures.sensitivity.is_some() } else { !figures.in_doubt };
        Self::new(measure, &figures.money.unwrap_or_default(), &figures.sensitivity.unwrap_or_default(), is_certain)
    }

    fn new(measure: Measure, money: &Money, sensitivity: &Sensitivity, is_certain: bool) -> Self {
        let amount = match measure {
            // the shares of the funds follow from the MTM
            Measure::Mtm | Measure::MtmPercent | Measure::LossPercent => money.day_mtm,
            Measure::TradesMtm => money.trades_mtm,
            Measure::GrossExposure => money.exposure,
            Measure::NetExposure => money.value,
            Measure::Cost => money.cost,
            Measure::Bought => money.bought,
            Measure::Sold => money.sold,
            Measure::Turnover => money.bought + money.sold,
            Measure::Delta => sensitivity.delta,
            Measure::Margin
            | Measure::MarginPercent
            | Measure::MarginAvailable
            | Measure::PeakMargin
            | Measure::PeakShortfall
            | Measure::Quantity
            | Measure::OpenInterest
            | Measure::OpenInterestPercent
            | Measure::DeltaOpenInterest
            | Measure::DeltaOpenInterestPercent => return Self { amount: Decimal::ZERO, is_certain: false },
        };
        Self { amount, is_certain }
    }

    fn add(&mut self, other: Self) {
        self.amount += other.amount;
        self.is_certain &= other.is_certain;
    }
}

const fn unknown(about: About) -> Value {
    Value { about, amount: None, is_certain: false }
}

const fn certain(about: About, amount: Decimal) -> Value {
    Value { about, amount: Some(amount), is_certain: true }
}

fn of_underlyings(quantities: &[OfUnderlying<'_>]) -> Vec<Value> {
    quantities.iter().map(|of| certain(About::Underlying(of.id), of.quantity)).collect()
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use jiff::civil::{Date, date};
    use kernel::{Segment, ist};
    use margin::{Choices, ClientMargin, Margin, Margins, Parts, Peak, PeakOf, SegmentMargin, UnderlyingMargin};
    use market_data::{Greeks, Market, Quote, VolatilityFrom};
    use positions::{Opening, OpeningLine};
    use reference::{
        ClientFunds, ClosingPrices, Contract, DayState, Funds, Identity, SegmentDay, Side, Snapshot, Terms, Underlying,
        UnderlyingKind,
    };
    use rust_decimal::dec;

    use super::*;
    use crate::application::round::{Basis, Seen, figures, held_or_traded};
    use crate::domain::open_interest::DeltaOpenInterest;
    use crate::domain::rule::line::RuleLine;
    use crate::domain::rule::{Rule, Rules};

    const DAY: Date = date(2026, 12, 29);
    const ALPHA: i64 = 1;
    const BETA: i64 = 2;
    const FUTURE: i64 = 11;
    const CALL: i64 = 12;
    const SHARE: i64 = 13;

    /// C1 has 100 futures and 50 sold options on one share, and 10 of another share.
    struct Desk {
        live: Live,
        basis: Basis,
        margins: MarginsInUse,
    }

    impl Desk {
        fn new() -> Self {
            Self::with_greeks(true)
        }

        fn with_greeks(has_greeks: bool) -> Self {
            let expiry = date(2027, 1, 28);
            let future = Identity::Future { symbol: "ALPHA".into(), expiry };
            let call = Identity::Option { symbol: "ALPHA".into(), expiry, strike: dec!(100), side: Side::Call };
            let share = Identity::Cash { symbol: "BETA".into(), series: Some("EQ".into()) };
            let contract = |id, identity, underlying_id, settled| Contract {
                id,
                identity,
                terms: Terms {
                    token: id,
                    name: None,
                    lot_size: 1,
                    multiplier: Decimal::ONE,
                    tick_size: None,
                    units: Decimal::ONE,
                    asset_code: None,
                },
                underlying_id,
                closing: Some(ClosingPrices { settlement: Some(settled), close: Some(settled), ..Default::default() }),
            };
            let of = |contracts| SegmentDay::new(DAY, DayState::Ready, contracts);
            let derivatives = vec![contract(FUTURE, future, ALPHA, dec!(90)), contract(CALL, call, ALPHA, dec!(10))];
            let shares = vec![contract(SHARE, share, BETA, dec!(200))];
            let underlying =
                |symbol: &str| Underlying { kind: UnderlyingKind::Share, symbol: symbol.into(), isin: None };
            let snapshot = Arc::new(Snapshot {
                days: [(Segment::NseFo, of(derivatives)), (Segment::NseCash, of(shares))].into(),
                underlyings: [(ALPHA, underlying("ALPHA")), (BETA, underlying("BETA"))].into(),
                ..Snapshot::default()
            });
            let line = |contract, quantity, cost| OpeningLine { client: "C1".into(), contract, quantity, cost };
            let lines = vec![line(FUTURE, 100, dec!(9000)), line(CALL, -50, dec!(-500)), line(SHARE, 10, dec!(1900))];
            let opening = Opening { day: DAY, lines, booked: vec![], unrecognised: vec![] };
            let mut live = Live::new(Arc::clone(&snapshot), &opening, &[], &Default::default(), None);
            let greeks = Greeks {
                volatility: 0.2,
                volatility_from: VolatilityFrom::LastTrade,
                underlying_traded_today: true,
                delta: 0.4,
                gamma: 0.0,
                theta: 0.0,
                vega: 0.0,
                theoretical: dec!(12),
            };
            let quote = |last| Quote { last: Some(last), traded_today: true, ..Quote::default() };
            let quotes = [
                (FUTURE, quote(dec!(80))),
                (CALL, Quote { greeks: has_greeks.then_some(greeks), ..quote(dec!(12)) }),
                (SHARE, quote(dec!(210))),
            ];
            live.revalue(&Market::made_up(Arc::clone(&snapshot), quotes));
            let funds = ClientFunds { ledger: dec!(10000), ad_hoc: dec!(0) };
            let basis = Basis {
                day: DAY,
                funds: Funds { of: Some(DAY), by_client: [("C1".into(), funds)].into() },
                delta_open_interest: DeltaOpenInterest {
                    of: Some(DAY),
                    clients: [("C1".into(), [(ALPHA, dec!(-300))].into())].into(),
                    unknown: 0,
                },
                market_wide: MarketWide { of: Some(DAY), limits: [(ALPHA, dec!(10000))].into() },
                ..Basis::empty(&snapshot, DAY)
            };
            let margins = MarginsInUse::new(Some(margins(snapshot)), DAY, ist::at(DAY, 10, 0));
            Self { live, basis, margins }
        }

        /// By the place that an alert names.
        fn values(&self, figure: &str, underlyings: &'static str) -> Vec<(String, Option<Decimal>, bool)> {
            let client = Arc::from("C1");
            let now = Seen { margins: self.margins.clone(), ..Seen::default() };
            let positions = held_or_traded(&self.live, &client);
            let figures = figures(&self.live, &self.basis, &client, &positions, &now);
            let known = Known {
                live: &self.live,
                figures: &figures,
                positions: &positions,
                margins: &self.margins,
                market_wide: &self.basis.market_wide,
            };
            let fields = [("name", "One"), ("figure", figure), ("condition", "> 0"), ("underlyings", underlyings)];
            let line = RuleLine::read(|name| fields.iter().find(|(f, _)| *f == name).map(|(_, text)| *text)).unwrap();
            let rules = Rules::new(vec![Rule { id: 1, line }], self.live.snapshot());
            let values = known.values(rules.of_client("C1", None)[0]);
            values.into_iter().map(|v| (known.place(v.about), v.amount, v.is_certain)).collect()
        }

        fn amounts(&self, figure: &str) -> Vec<(String, Decimal)> {
            let certain = |(place, amount, is_certain): (String, Option<Decimal>, bool)| {
                assert!(is_certain, "{figure}{place}");
                (place, amount.unwrap().normalize())
            };
            self.values(figure, "").into_iter().map(certain).collect()
        }

        /// Of a figure that a client has once.
        fn amount(&self, figure: &str) -> Decimal {
            let amounts = self.amounts(figure);
            assert_eq!((amounts.len(), amounts[0].0.as_str()), (1, ""), "{figure}");
            amounts[0].1
        }
    }

    /// 3000 for the one share and 1000 for the other. It was 12000 before.
    fn margins(day: Arc<Snapshot>) -> Arc<Margins> {
        let of = |segment, underlying, amount| SegmentMargin {
            segment,
            underlyings: vec![UnderlyingMargin {
                underlying,
                spans: vec![],
                parts: Parts { exposure: amount, ..Parts::default() },
            }],
        };
        let segments = vec![of(Segment::NseFo, ALPHA, dec!(3000)), of(Segment::NseCash, BETA, dec!(1000))];
        let now = Margin { segments, missing: vec![] };
        let margin = ClientMargin { now, has_all_positions: true, ..ClientMargin::default() };
        let peak =
            Peak { margin: dec!(12000), at: ist::at(DAY, 9, 30), is_complete: true, file: None, file_hash: None };
        Arc::new(Margins {
            bases: Arc::new(Choices::default().load(Path::new(""), Arc::clone(&day))),
            day,
            at: ist::at(DAY, 10, 0),
            missing_sources: vec![],
            clients: [("C1".into(), Arc::new(margin))].into(),
            accounts: Default::default(),
            peaks: [("C1".into(), vec![(PeakOf::Everything, peak)])].into(),
        })
    }

    fn at(places: &[(&str, Decimal)]) -> Vec<(String, Decimal)> {
        places.iter().map(|(place, amount)| (place.to_string(), *amount)).collect()
    }

    #[test]
    fn r28_the_figures_of_a_client_are_those_of_all_positions_together() {
        let desk = Desk::new();
        for (figure, amount) in [
            // -1000 in futures, -100 in options and 100 in shares
            ("mtm", dec!(-1000)),
            ("trades_mtm", dec!(0)),
            ("gross_exposure", dec!(10700)),
            ("net_exposure", dec!(9500)),
            ("cost", dec!(10400)),
            ("turnover", dec!(0)),
            ("mtm_percent", dec!(-10)),
            ("loss_percent", dec!(10)),
            ("options_mtm", dec!(-100)),
            ("options_cost", dec!(-500)),
            ("futures_mtm", dec!(-1000)),
            ("shares_mtm", dec!(100)),
            ("margin", dec!(4000)),
            ("margin_percent", dec!(40)),
            ("margin_available", dec!(6000)),
            ("peak_margin", dec!(12000)),
            ("peak_shortfall", dec!(2000)),
        ] {
            assert_eq!(desk.amount(figure), amount, "{figure}");
        }
    }

    #[test]
    fn r28_a_rule_on_a_part_looks_at_each_of_them() {
        let desk = Desk::new();
        assert_eq!(desk.amounts("segment_mtm"), at(&[("in NSE cash", dec!(100)), ("in NSE F&O", dec!(-1100))]));
        assert_eq!(desk.amounts("segment_loss_percent"), at(&[("in NSE cash", dec!(0)), ("in NSE F&O", dec!(11))]));
        assert_eq!(desk.amounts("underlying_mtm"), at(&[("in ALPHA", dec!(-1100)), ("in BETA", dec!(100))]));
        assert_eq!(desk.amounts("underlying_delta"), at(&[("in ALPHA", dec!(80)), ("in BETA", dec!(10))]));
        assert_eq!(desk.amounts("underlying_margin"), at(&[("in ALPHA", dec!(3000)), ("in BETA", dec!(1000))]));
        assert_eq!(desk.amounts("underlying_margin_percent"), at(&[("in ALPHA", dec!(75)), ("in BETA", dec!(25))]));
        assert_eq!(desk.amounts("underlying_open_interest"), at(&[("in ALPHA", dec!(150))]));
        assert_eq!(desk.amounts("underlying_open_interest_percent"), at(&[("in ALPHA", dec!(1.5))]));
        assert_eq!(desk.amounts("underlying_delta_open_interest"), at(&[("in ALPHA", dec!(-300))]));
        assert_eq!(desk.amounts("underlying_delta_open_interest_percent"), at(&[("in ALPHA", dec!(3))]));
        let quantities = [
            ("in NSE F&O ALPHA 28 Jan 2027 future", dec!(100)),
            ("in NSE F&O ALPHA 28 Jan 2027 100 call", dec!(-50)),
            ("in NSE cash BETA EQ", dec!(10)),
        ];
        assert_eq!(desk.amounts("position_quantity"), at(&quantities));
    }

    #[test]
    fn r28_a_rule_can_name_its_underlyings() {
        let desk = Desk::new();
        let places = |figure| desk.values(figure, "BETA").into_iter().map(|v| v.0).collect::<Vec<_>>();
        assert_eq!(places("underlying_mtm"), ["in BETA"]);
        assert_eq!(places("underlying_margin"), ["in BETA"]);
        assert_eq!(places("position_mtm"), ["in NSE cash BETA EQ"]);
        assert_eq!(places("position_quantity"), ["in NSE cash BETA EQ"]);
    }

    #[test]
    fn r28_every_figure_that_the_desk_can_choose_is_known() {
        let desk = Desk::new();
        for figure in Figure::all() {
            assert!(!desk.amounts(&figure.code()).is_empty(), "{}", figure.code());
        }
    }

    #[test]
    fn e3_a_figure_with_something_missing_is_uncertain_and_never_zero() {
        let unknown = |place: &str| vec![(place.to_string(), None, false)];
        let mut desk = Desk::new();
        desk.basis.funds.by_client.clear();
        assert_eq!(desk.values("loss_percent", "")[0].1, None);
        assert_eq!(desk.values("margin_available", "")[0].1, None);
        let in_segments = desk.values("segment_loss_percent", "").into_iter().map(|v| v.1).collect::<Vec<_>>();
        assert_eq!(in_segments, [Some(dec!(0)), None], "no loss is no share of any funds");

        let desk = Desk { margins: MarginsInUse::default(), ..Desk::new() };
        for figure in ["margin", "margin_available", "peak_margin", "underlying_margin"] {
            assert_eq!(desk.values(figure, ""), unknown(""), "{figure}");
        }

        let mut desk = Desk::new();
        desk.basis.market_wide = MarketWide::default();
        assert_eq!(desk.values("underlying_open_interest_percent", ""), unknown(""));
    }

    #[test]
    fn e3_a_delta_is_not_known_while_an_option_that_can_cover_the_rest_has_none() {
        let desk = Desk::with_greeks(false);
        let known = |figure| desk.values(figure, "").into_iter().map(|v| v.1).collect::<Vec<_>>();
        assert_eq!(known("underlying_delta"), [None, Some(dec!(10))]);
        assert_eq!(known("position_delta"), [Some(dec!(100)), None, Some(dec!(10))]);
        assert!(known("underlying_mtm").iter().all(Option::is_some));
    }

    #[test]
    fn e3_while_a_position_is_missing_no_rule_that_goes_by_positions_ends_its_alert() {
        let desk = Desk::new();
        let client = Arc::from("C1");
        let all = held_or_traded(&desk.live, &client);
        let unsure = |positions: &[PositionView<'_>], misses_positions| {
            let incomplete = [Arc::clone(&client)].into_iter().filter(|_| misses_positions).collect();
            let now = Seen { margins: desk.margins.clone(), incomplete, ..Seen::default() };
            let known = Known {
                live: &desk.live,
                figures: &figures(&desk.live, &desk.basis, &client, positions, &now),
                positions,
                margins: &desk.margins,
                market_wide: &desk.basis.market_wide,
            };
            let rule = |(id, figure): (i64, &'static str)| {
                let fields = [("name", figure), ("figure", figure), ("condition", "< -99999")];
                let field = |name: &str| fields.iter().find(|(f, _)| *f == name).map(|(_, text)| *text);
                Rule { id, line: RuleLine::read(field).unwrap() }
            };
            let rules = [(1, "mtm"), (2, "position_quantity"), (3, "underlying_delta_open_interest")].map(rule);
            let rules = Rules::new(rules.into(), desk.live.snapshot());
            let mut out = Checked::default();
            known.check(&rules.of_client("C1", None), &mut out);
            assert_eq!(out.findings, []);
            out.unsure
        };
        assert_eq!(unsure(&all, false), []);
        assert_eq!(unsure(&all, true), [1, 2].map(Reason::Rule), "the exchange counts by itself");
        assert_eq!(unsure(&[], true), [1, 2, 3].map(Reason::Rule));
        assert_eq!(unsure(&[], false), []);
    }
}
