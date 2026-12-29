//! Compares what a client holds and gained with the client's limits.

use std::collections::BTreeMap;
use std::sync::Arc;

use kernel::Segment;
use reference::Contract;
use rust_decimal::Decimal;

use crate::domain::alert::{About, Finding, Reason, Severity, Subject};
use crate::domain::limit::{ClientLimits, Limit, Limited};
use crate::domain::words::{percent, quantity, rupees, whole};

const HUNDRED: Decimal = Decimal::ONE_HUNDRED;

/// All positions of a client, or those in one segment. In rupees.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sums {
    /// What the client gained today.
    pub day_mtm: Decimal,
    /// What all positions are worth, bought and sold added up.
    pub gross_exposure: Decimal,
    /// The same with sold positions below zero.
    pub net_exposure: Decimal,
    /// Whether a price or a rate was missing, so that the others are not the whole truth.
    pub in_doubt: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MarginInUse {
    pub total: Decimal,
    /// False when something was missing, so that the margin is too low.
    pub is_complete: bool,
}

impl MarginInUse {
    pub const fn none() -> Self {
        Self { total: Decimal::ZERO, is_complete: true }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct HeldPosition<'a> {
    pub contract: &'a Contract,
    pub segment: Segment,
    /// Below zero when sold.
    pub net: i64,
}

/// A quantity of one underlying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfUnderlying<'a> {
    pub id: i64,
    pub symbol: &'a str,
    pub quantity: Decimal,
}

/// What is known of a client at one moment.
#[derive(Debug, Clone, Default)]
pub struct ClientFigures<'a> {
    pub client: Arc<str>,
    /// `None` when nobody has entered any.
    pub funds: Option<Decimal>,
    /// Whether there are trades or opening lines that are not in the positions.
    pub misses_positions: bool,
    /// `None` until margins are known.
    pub margin: Option<MarginInUse>,
    pub total: Sums,
    pub segments: Vec<(Segment, Sums)>,
    pub positions: Vec<HeldPosition<'a>>,
    /// Open quantities in futures and options.
    pub open_interest: Vec<OfUnderlying<'a>>,
    /// As the clearing corporation counts it at the end of a day, below zero when sold.
    pub delta_open_interest: Vec<OfUnderlying<'a>>,
}

/// How much of one limit a client uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Usage {
    pub limited: Limited,
    /// Of a limit on each contract or each underlying: the one that uses most of it.
    pub about: About,
    /// Counted as `limited` is. `None` when it cannot be said: a share of funds that are missing, zero or below zero.
    pub figure: Option<Decimal>,
    pub limit: Decimal,
    pub severity: Option<Severity>,
}

impl Usage {
    /// In %. `None` also for a limit of zero.
    pub fn share(&self) -> Option<Decimal> {
        self.figure?.checked_div(self.limit)?.checked_mul(HUNDRED)
    }
}

/// What a round of checks says about one client.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Checked {
    pub findings: Vec<Finding>,
    /// Every limit that applies to the client now.
    pub usage: Vec<Usage>,
    /// What could not be checked, or only with figures that are too low. An open alert about it stays.
    pub unsure: Vec<Reason>,
}

/// `rules_need_funds` says whether a rule of the desk goes by them too.
pub fn check(client: &ClientFigures<'_>, limits: &ClientLimits<'_>, rules_need_funds: bool) -> Checked {
    let mut out = Round { client, checked: Checked::default() };
    if limits.need_funds() || rules_need_funds {
        out.funds();
    }
    out.margin(limits);
    let segments = client.segments.iter().map(|(segment, sums)| (Some(*segment), sums));
    for (segment, sums) in std::iter::once((None, &client.total)).chain(segments) {
        out.loss(limits, segment, sums);
        out.exposure(limits, segment, sums);
    }
    out.positions(limits);
    out.open_interest(limits, Limited::OpenInterest, "open in futures and options", &client.open_interest);
    let in_futures = "open in futures by the exchange's count";
    out.open_interest(limits, Limited::DeltaOpenInterest, in_futures, &client.delta_open_interest);
    if client.misses_positions {
        use Limited::{GrossExposure, Loss, NetExposure, OpenInterest, Position};
        let of_positions = [Loss, GrossExposure, NetExposure, Position, OpenInterest];
        out.checked.unsure.extend(of_positions.into_iter().filter(|l| limits.have(*l)).map(Reason::Limit));
    }
    out.checked
}

struct Round<'a> {
    client: &'a ClientFigures<'a>,
    checked: Checked,
}

impl Round<'_> {
    fn find(&mut self, reason: Reason, about: About, severity: Severity, message: String) {
        let subject = Subject { who: Arc::clone(&self.client.client), reason, about };
        self.checked.findings.push(Finding { subject, severity, is_pressing: false, message });
    }

    fn uses(&mut self, limit: &Limit, about: About, figure: Option<Decimal>, severity: Option<Severity>) {
        self.checked.usage.push(Usage { limited: limit.limited, about, figure, limit: limit.amount, severity });
    }

    fn funds(&mut self) {
        if self.client.funds.is_some() || self.client.positions.is_empty() {
            return;
        }
        let message = "no funds are entered, so the limits and rules that go by them cannot be checked".to_string();
        self.find(Reason::FundsMissing, About::Everything, Severity::Warning, message);
    }

    fn margin(&mut self, limits: &ClientLimits<'_>) {
        let Some(limit) = limits.on_total(Limited::MarginUsed, None) else { return };
        let reason = Reason::Limit(Limited::MarginUsed);
        if !self.client.margin.is_some_and(|m| m.is_complete) {
            self.checked.unsure.push(reason);
        }
        match self.client.margin {
            Some(margin) => self.share_of_funds(limit, About::Everything, "margin", margin.total),
            None => self.uses(limit, About::Everything, None, None),
        }
    }

    fn loss(&mut self, limits: &ClientLimits<'_>, segment: Option<Segment>, sums: &Sums) {
        let Some(limit) = limits.on_total(Limited::Loss, segment) else { return };
        if sums.in_doubt {
            self.checked.unsure.push(Reason::Limit(Limited::Loss));
        }
        let what = segment.map_or("loss".to_string(), |s| format!("loss in {s}"));
        self.share_of_funds(limit, segment.map_or(About::Everything, About::Segment), &what, -sums.day_mtm);
    }

    /// `amount` is in rupees and the limit in % of the funds. Without any funds of one's own nothing is allowed.
    fn share_of_funds(&mut self, limit: &Limit, about: About, what: &str, amount: Decimal) {
        if amount <= Decimal::ZERO {
            self.uses(limit, about, Some(Decimal::ZERO), None);
            return;
        }
        let reason = Reason::Limit(limit.limited);
        let Some(funds) = self.client.funds else {
            self.checked.unsure.push(reason);
            self.uses(limit, about, None, None);
            return;
        };
        if funds <= Decimal::ZERO {
            self.uses(limit, about, None, Some(Severity::Breach));
            let message = format!("{what} of {} with funds of {}", rupees(amount), rupees(funds));
            self.find(reason, about, Severity::Breach, message);
            return;
        }
        // tiny funds make a share that no longer fits a decimal
        let share = amount.checked_div(funds).and_then(|s| s.checked_mul(HUNDRED)).unwrap_or(Decimal::MAX);
        let severity = severity(share, limit);
        self.uses(limit, about, Some(share), severity);
        if let Some(severity) = severity {
            let (amount, funds) = (rupees(amount), rupees(funds));
            let share = if share == Decimal::MAX { "far more than all".to_string() } else { percent(share) };
            let limit = percent(limit.amount);
            self.find(
                reason,
                about,
                severity,
                format!("{what} {share} of the funds, limit {limit}: {amount} of {funds}"),
            );
        }
    }

    fn exposure(&mut self, limits: &ClientLimits<'_>, segment: Option<Segment>, sums: &Sums) {
        let about = segment.map_or(About::Everything, About::Segment);
        for (limited, what, amount) in [
            (Limited::GrossExposure, "gross exposure", sums.gross_exposure),
            (Limited::NetExposure, "net exposure", sums.net_exposure),
        ] {
            let Some(limit) = limits.on_total(limited, segment) else { continue };
            if sums.in_doubt {
                self.checked.unsure.push(Reason::Limit(limited));
            }
            let severity = severity(amount.abs(), limit);
            self.uses(limit, about, Some(amount.abs()), severity);
            if let Some(severity) = severity {
                let place = segment.map(|s| format!(" in {s}")).unwrap_or_default();
                let message = format!("{what}{place} {}, limit {}", rupees(amount), rupees(limit.amount));
                self.find(Reason::Limit(limited), about, severity, message);
            }
        }
    }

    fn positions(&mut self, limits: &ClientLimits<'_>) {
        let client = self.client;
        let mut largest: BTreeMap<Segment, (Decimal, &HeldPosition<'_>)> = BTreeMap::new();
        for position in &client.positions {
            let Some(limit) = limits.on_position(position.segment) else { continue };
            let size = Decimal::from(position.net.unsigned_abs());
            let most = largest.entry(position.segment).or_insert((size, position));
            if size > most.0 {
                *most = (size, position);
            }
            if let Some(severity) = severity(size, limit) {
                let side = if position.net < 0 { "sold" } else { "bought" };
                let size = quantity(position.net.saturating_abs());
                let (segment, contract) = (position.segment, &position.contract.identity);
                let message = format!("{segment} {contract}: {size} {side}, limit {}", limit.amount.normalize());
                self.find(Reason::Limit(Limited::Position), About::Contract(position.contract.id), severity, message);
            }
        }
        for (segment, (size, position)) in largest {
            let Some(limit) = limits.on_position(segment) else { continue };
            self.uses(limit, About::Contract(position.contract.id), Some(size), severity(size, limit));
        }
    }

    fn open_interest(&mut self, limits: &ClientLimits<'_>, limited: Limited, what: &str, all: &[OfUnderlying<'_>]) {
        let Some(limit) = limits.on_total(limited, None) else { return };
        if let Some(most) = all.iter().max_by_key(|of| of.quantity.abs()) {
            let size = most.quantity.abs();
            self.uses(limit, About::Underlying(most.id), Some(size), severity(size, limit));
        }
        for of in all {
            let size = of.quantity.abs();
            if let Some(severity) = severity(size, limit) {
                let message = format!("{}: {} {what}, limit {}", of.symbol, whole(size), limit.amount.normalize());
                self.find(Reason::Limit(limited), About::Underlying(of.id), severity, message);
            }
        }
    }
}

/// Exactly at the limit is no breach.
fn severity(figure: Decimal, limit: &Limit) -> Option<Severity> {
    if figure > limit.amount {
        return Some(Severity::Breach);
    }
    let near = limit.amount * limit.warn_percent / HUNDRED;
    (near > Decimal::ZERO && figure >= near).then_some(Severity::Warning)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use reference::{Identity, Side, Terms};
    use rust_decimal::dec;

    use super::*;
    use crate::domain::limit::{Limits, Scope, USUAL_WARNING};

    const LAKH: Decimal = dec!(100000);

    fn limits(of: &[(Option<Segment>, Limited, Decimal)]) -> Limits {
        Limits::new(of.iter().map(|(segment, limited, amount)| Limit {
            scope: Scope::Everyone,
            segment: *segment,
            limited: *limited,
            amount: *amount,
            warn_percent: USUAL_WARNING,
        }))
    }

    fn contract() -> Contract {
        let (expiry, strike) = (date(2026, 12, 29), dec!(25000));
        Contract {
            id: 7,
            identity: Identity::Option { symbol: "INDEX".into(), expiry, strike, side: Side::Call },
            terms: Terms {
                token: 1,
                name: None,
                lot_size: 1,
                multiplier: Decimal::ONE,
                tick_size: None,
                units: Decimal::ONE,
                asset_code: None,
            },
            underlying_id: 3,
            closing: None,
        }
    }

    fn position(contract: &Contract, net: i64) -> HeldPosition<'_> {
        HeldPosition { contract, segment: Segment::NseFo, net }
    }

    /// Severities by what they are about.
    fn found(client: &ClientFigures<'_>, limits: &Limits) -> Vec<(Reason, About, Severity)> {
        let checked = check(client, &limits.of_client("C1", None), false);
        checked.findings.iter().map(|f| (f.subject.reason, f.subject.about, f.severity)).collect()
    }

    fn message(client: &ClientFigures<'_>, limits: &Limits) -> String {
        check(client, &limits.of_client("C1", None), false).findings[0].message.clone()
    }

    const MARGIN: Reason = Reason::Limit(Limited::MarginUsed);
    const LOSS: Reason = Reason::Limit(Limited::Loss);

    /// With 5 lakh of margin in use and a loss of 90,000.
    fn client(funds: Option<Decimal>, contract: &Contract) -> ClientFigures<'_> {
        ClientFigures {
            client: "C1".into(),
            funds,
            margin: Some(MarginInUse { total: dec!(5) * LAKH, is_complete: true }),
            total: Sums { day_mtm: dec!(-90000), ..Sums::default() },
            positions: vec![position(contract, 1)],
            ..ClientFigures::default()
        }
    }

    #[test]
    fn r5_margin_and_loss_are_measured_by_the_funds() {
        let (contract, limits) =
            (contract(), limits(&[(None, Limited::MarginUsed, dec!(80)), (None, Limited::Loss, dec!(10))]));
        assert_eq!(
            found(&client(Some(dec!(10) * LAKH), &contract), &limits),
            [(LOSS, About::Everything, Severity::Warning)]
        );
        let poor = client(Some(LAKH), &contract);
        let both = [(MARGIN, About::Everything, Severity::Breach), (LOSS, About::Everything, Severity::Breach)];
        assert_eq!(found(&poor, &limits), both);
        assert_eq!(message(&poor, &limits), "margin 500 % of the funds, limit 80 %: ₹5,00,000 of ₹1,00,000");
        // a share too large for a number is still a breach
        assert_eq!(found(&client(Some(dec!(0.0000000000000000000000001)), &contract), &limits), both);
    }

    #[test]
    fn r8_with_funds_of_zero_or_below_any_margin_and_any_loss_is_a_breach_in_rupees() {
        let contract = contract();
        let limits = limits(&[
            (None, Limited::MarginUsed, dec!(80)),
            (None, Limited::Loss, dec!(10)),
            (Some(Segment::NseFo), Limited::Loss, dec!(10)),
        ]);
        for funds in [dec!(0), dec!(-500000)] {
            let mut client = client(Some(funds), &contract);
            client.segments = vec![(Segment::NseFo, client.total), (Segment::Mcx, client.total)];
            let everything = [
                (MARGIN, About::Everything, Severity::Breach),
                (LOSS, About::Everything, Severity::Breach),
                (LOSS, About::Segment(Segment::NseFo), Severity::Breach),
            ];
            assert_eq!(found(&client, &limits), everything);
        }
        assert_eq!(message(&client(Some(dec!(0)), &contract), &limits), "margin of ₹5,00,000 with funds of ₹0");
        // nothing in use and nothing lost
        let idle = ClientFigures {
            margin: Some(MarginInUse { total: dec!(0), is_complete: true }),
            total: Sums::default(),
            ..client(Some(dec!(-1)), &contract)
        };
        assert_eq!(found(&idle, &limits), []);
    }

    #[test]
    fn r9_a_client_without_funds_has_an_alert_of_its_own_and_no_breach() {
        let contract = contract();
        let needs_funds = limits(&[(None, Limited::MarginUsed, dec!(80)), (None, Limited::Loss, dec!(10))]);
        let missing = client(None, &contract);
        assert_eq!(found(&missing, &needs_funds), [(Reason::FundsMissing, About::Everything, Severity::Warning)]);
        let checked = check(&missing, &needs_funds.of_client("C1", None), false);
        assert_eq!(checked.unsure, [MARGIN, LOSS]);
        // nobody asks for funds without a limit or a rule that needs them, or without positions
        assert_eq!(found(&missing, &limits(&[(None, Limited::GrossExposure, dec!(1))])), []);
        assert_eq!(check(&missing, &limits(&[]).of_client("C1", None), true).findings.len(), 1);
        assert_eq!(found(&ClientFigures { positions: vec![], ..missing }, &needs_funds), []);
    }

    #[test]
    fn r6_above_the_limit_is_a_breach_and_at_the_limit_is_none() {
        let limits = limits(&[(None, Limited::GrossExposure, dec!(100)), (None, Limited::NetExposure, dec!(50))]);
        let at = |gross, net| ClientFigures {
            total: Sums { gross_exposure: gross, net_exposure: net, ..Sums::default() },
            ..ClientFigures::default()
        };
        let severities = |client: ClientFigures<'_>| found(&client, &limits).iter().map(|f| f.2).collect::<Vec<_>>();
        assert_eq!(severities(at(dec!(100.01), dec!(0))), [Severity::Breach]);
        assert_eq!(severities(at(dec!(100), dec!(0))), [Severity::Warning]);
        // more sold than bought counts as much as the other way round
        assert_eq!(severities(at(dec!(51), dec!(-51))), [Severity::Breach]);
        assert_eq!(message(&at(dec!(0), dec!(-51)), &limits), "net exposure -₹51, limit ₹50");
    }

    #[test]
    fn r7_there_is_a_warning_from_the_share_that_the_line_sets() {
        let warned = |figure, warn_percent| {
            severity(
                figure,
                &Limit {
                    scope: Scope::Everyone,
                    segment: None,
                    limited: Limited::Loss,
                    amount: dec!(10),
                    warn_percent,
                },
            )
        };
        assert_eq!(warned(dec!(7.99), USUAL_WARNING), None);
        assert_eq!(warned(dec!(8), USUAL_WARNING), Some(Severity::Warning));
        assert_eq!(warned(dec!(5), dec!(50)), Some(Severity::Warning));
        assert_eq!(warned(dec!(10), dec!(0)), None);
        assert_eq!(warned(dec!(10.1), dec!(0)), Some(Severity::Breach));
    }

    #[test]
    fn e3_a_trade_that_is_not_in_the_positions_puts_every_limit_on_them_in_doubt() {
        let limits = limits(&[
            (None, Limited::Loss, dec!(10)),
            (Some(Segment::NseFo), Limited::Position, dec!(1000)),
            (None, Limited::DeltaOpenInterest, dec!(1000)),
        ]);
        let unsure = |misses_positions| {
            let client = ClientFigures { misses_positions, ..ClientFigures::default() };
            check(&client, &limits.of_client("C1", None), false).unsure
        };
        assert_eq!(unsure(true), [Limited::Loss, Limited::Position].map(Reason::Limit));
        assert!(unsure(false).is_empty());
    }

    #[test]
    fn r5_positions_and_open_interest_are_limited_by_quantity() {
        let contract = contract();
        let limits = limits(&[(None, Limited::Position, dec!(1000)), (None, Limited::OpenInterest, dec!(5000))]);
        let client = ClientFigures {
            positions: vec![position(&contract, -1500)],
            open_interest: vec![OfUnderlying { id: 3, symbol: "INDEX", quantity: dec!(4500) }],
            ..ClientFigures::default()
        };
        let expected = [
            (Reason::Limit(Limited::Position), About::Contract(7), Severity::Breach),
            (Reason::Limit(Limited::OpenInterest), About::Underlying(3), Severity::Warning),
        ];
        assert_eq!(found(&client, &limits), expected);
        assert_eq!(message(&client, &limits), "NSE F&O INDEX 29 Dec 2026 25000 call: 1,500 sold, limit 1000");
    }

    #[test]
    fn e3_without_a_price_a_loss_or_an_exposure_is_never_proven_to_be_small() {
        let limits = limits(&[(None, Limited::Loss, dec!(10)), (None, Limited::NetExposure, dec!(1000))]);
        let sums = |in_doubt| ClientFigures {
            funds: Some(LAKH),
            total: Sums { net_exposure: dec!(2000), in_doubt, ..Sums::default() },
            ..ClientFigures::default()
        };
        let checked = check(&sums(true), &limits.of_client("C1", None), false);
        assert_eq!(checked.unsure, [LOSS, Reason::Limit(Limited::NetExposure)]);
        assert_eq!(checked.findings.len(), 1, "what is over a limit all the same still has its alert");
        assert!(check(&sums(false), &limits.of_client("C1", None), false).unsure.is_empty());
    }

    #[test]
    fn e3_a_margin_that_is_too_low_can_break_a_limit_but_never_proves_that_all_is_well() {
        let (contract, limits) = (contract(), limits(&[(None, Limited::MarginUsed, dec!(80))]));
        let mut client = client(Some(LAKH), &contract);
        client.margin = Some(MarginInUse { total: LAKH, is_complete: false });
        let checked = check(&client, &limits.of_client("C1", None), false);
        assert_eq!((checked.findings.len(), &checked.unsure[..]), (1, &[MARGIN][..]));
        client.margin = None;
        let checked = check(&client, &limits.of_client("C1", None), false);
        assert_eq!((checked.findings.len(), &checked.unsure[..]), (0, &[MARGIN][..]));
    }

    #[test]
    fn the_use_of_every_limit_that_applies_is_known() {
        let contract = contract();
        let limits = limits(&[
            (None, Limited::Loss, dec!(10)),
            (None, Limited::NetExposure, dec!(0)),
            (None, Limited::Position, dec!(1000)),
            (None, Limited::OpenInterest, dec!(5000)),
        ]);
        let of = |funds| {
            let client = ClientFigures {
                positions: vec![position(&contract, 100), position(&contract, -900), position(&contract, 200)],
                open_interest: vec![OfUnderlying { id: 3, symbol: "INDEX", quantity: dec!(1200) }],
                ..client(funds, &contract)
            };
            let usage = check(&client, &limits.of_client("C1", None), false).usage;
            usage.iter().map(|u| (u.limited, u.figure, u.share(), u.severity)).collect::<Vec<_>>()
        };
        let quantities = [
            (Limited::NetExposure, Some(dec!(0)), None, None),
            (Limited::Position, Some(dec!(900)), Some(dec!(90)), Some(Severity::Warning)),
            (Limited::OpenInterest, Some(dec!(1200)), Some(dec!(24)), None),
        ];
        let lost = of(Some(dec!(20) * LAKH));
        assert_eq!((lost[0], &lost[1..]), ((Limited::Loss, Some(dec!(4.5)), Some(dec!(45)), None), &quantities[..]));
        assert_eq!(of(Some(dec!(0)))[0], (Limited::Loss, None, None, Some(Severity::Breach)));
        assert_eq!(of(None)[0], (Limited::Loss, None, None, None));
    }
}
