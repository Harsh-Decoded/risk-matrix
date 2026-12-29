//! What the desk should look at whatever the limits are: who trades, and positions that are odd in themselves.

use std::sync::Arc;

use reference::{Identity, Side};
use rust_decimal::Decimal;

use crate::domain::alert::{About, Finding, Reason, Severity, Subject};
use crate::domain::client::{Checked, HeldPosition};
use crate::domain::words::{number, quantity, rupees};

/// The series of NSE in which shares are traded for delivery only: the usual one, and those of small companies and of
/// companies that do not keep to the exchange's rules.
const TRADE_FOR_TRADE: [&str; 4] = ["BE", "BZ", "ST", "SZ"];

/// All that `check` finds.
pub const REASONS: [Reason; 4] =
    [Reason::TradeForTrade, Reason::SoldBelowWorth, Reason::UnknownClient, Reason::ClosedClient];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Client,
    /// Only the ID is known, from a trade or a position.
    Unknown,
    Closed,
}

/// A position that was held or traded today.
#[derive(Debug, Clone, Copy)]
pub struct Seen<'a> {
    pub held: HeldPosition<'a>,
    pub bought: i64,
    pub sold: i64,
    /// Where the open quantity breaks even, for one unit.
    pub average: Option<Decimal>,
    /// The price of the underlying.
    pub underlying: Option<Decimal>,
    /// What one unit of the contract's currency is worth.
    pub rupees: Option<Decimal>,
}

pub fn check(who: &Arc<str>, standing: Standing, positions: &[Seen<'_>], out: &mut Checked) {
    let mut find = |reason, about, message| {
        let subject = Subject { who: Arc::clone(who), reason, about };
        out.findings.push(Finding { subject, severity: Severity::Warning, is_pressing: false, message });
    };
    if !positions.is_empty() {
        let message = match standing {
            Standing::Client => None,
            Standing::Unknown => {
                Some((Reason::UnknownClient, format!("no client in the client list has the ID {who}, and it trades")))
            }
            Standing::Closed => {
                Some((Reason::ClosedClient, "is closed in the client list and has positions or trades".to_string()))
            }
        };
        message.into_iter().for_each(|(reason, message)| find(reason, About::Everything, message));
    }
    let mut is_sure = true;
    for seen in positions {
        let about = About::Contract(seen.held.contract.id);
        if let Some(message) = trade_for_trade(seen) {
            find(Reason::TradeForTrade, about, message);
        }
        match below_worth(seen) {
            Ok(message) => message.into_iter().for_each(|m| find(Reason::SoldBelowWorth, about, m)),
            Err(NoPrice) => is_sure = false,
        }
    }
    if !is_sure {
        out.unsure.push(Reason::SoldBelowWorth);
    }
}

fn trade_for_trade(seen: &Seen<'_>) -> Option<String> {
    let Identity::Cash { series: Some(series), .. } = &seen.held.contract.identity else { return None };
    TRADE_FOR_TRADE.contains(&series.as_str()).then(|| {
        let HeldPosition { segment, contract, net } = seen.held;
        let (name, bought, sold) = (&contract.identity, quantity(seen.bought), quantity(seen.sold));
        format!(
            "{segment} {name}: traded for delivery only, so buying and selling on one day do not cancel out; {bought} \
             bought and {sold} sold today, {} held",
            quantity(net)
        )
    })
}

struct NoPrice;

/// Whoever bought the option can exercise it. When that is worth more than where the position breaks even, the seller has
/// lost already, whatever its price is. What was bought back before counts with it.
fn below_worth(seen: &Seen<'_>) -> Result<Option<String>, NoPrice> {
    let HeldPosition { segment, contract, net } = seen.held;
    let Identity::Option { strike, side, .. } = &contract.identity else { return Ok(None) };
    let Some(average) = seen.average.filter(|_| net < 0) else { return Ok(None) };
    let price = seen.underlying.ok_or(NoPrice)?;
    let worth = match side {
        Side::Call => price - strike,
        Side::Put => strike - price,
    };
    let short = worth - average;
    if worth <= Decimal::ZERO || short.round_dp(2) <= Decimal::ZERO {
        return Ok(None);
    }
    let [average, worth, price] = [average, worth, price].map(|p| number(p.round_dp(2)));
    let in_all = seen.rupees.map(|rate| short * Decimal::from(net.unsigned_abs()) * contract.terms.multiplier * rate);
    let in_all = in_all.map(|amount| format!(", {} lost in all", rupees(amount))).unwrap_or_default();
    let (name, count) = (&contract.identity, quantity(net.saturating_abs()));
    Ok(Some(format!(
        "{segment} {name}: {count} sold, which break even at {average}, and each is worth {worth} when exercised at \
         {price}{in_all}"
    )))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::Segment;
    use reference::{Contract, Terms};
    use rust_decimal::dec;

    use super::*;

    fn contract(identity: Identity, multiplier: Decimal) -> Contract {
        let terms = Terms {
            token: 1,
            name: None,
            lot_size: 1,
            multiplier,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        Contract { id: 7, identity, terms, underlying_id: 3, closing: None }
    }

    fn seen(contract: &Contract, net: i64) -> Seen<'_> {
        let segment = if contract.identity.symbol() == "ACME" { Segment::NseCash } else { Segment::NseFo };
        Seen {
            held: HeldPosition { contract, segment, net },
            bought: 0,
            sold: net.unsigned_abs() as i64,
            average: Some(dec!(95)),
            underlying: Some(dec!(25120)),
            rupees: Some(Decimal::ONE),
        }
    }

    fn found(standing: Standing, positions: &[Seen<'_>]) -> Vec<(Reason, String)> {
        let mut out = Checked::default();
        check(&"C1".into(), standing, positions, &mut out);
        assert_eq!(out.unsure, []);
        out.findings.into_iter().map(|f| (f.subject.reason, f.message)).collect()
    }

    #[test]
    fn r29_a_share_that_is_traded_for_delivery_only_is_named_whatever_is_left_of_it() {
        let of = |series: &str| {
            let share = Identity::Cash { symbol: "ACME".into(), series: Some(series.into()) };
            found(Standing::Client, &[seen(&contract(share, Decimal::ONE), 0)]).len()
        };
        assert_eq!(["BE", "BZ", "ST", "SZ", "EQ", "SM"].map(of), [1, 1, 1, 1, 0, 0]);
        let share = contract(Identity::Cash { symbol: "ACME".into(), series: Some("BE".into()) }, Decimal::ONE);
        let message = &found(Standing::Client, &[seen(&share, -500)])[0].1;
        assert!(
            message.starts_with("NSE cash ACME BE: ") && message.contains("500 sold today, -500 held"),
            "{message}"
        );
    }

    #[test]
    fn r30_an_option_sold_for_less_than_it_is_worth_when_exercised_is_named() {
        let option = |side, strike| {
            let expiry = date(2026, 12, 29);
            contract(Identity::Option { symbol: "INDEX".into(), expiry, strike, side }, dec!(10))
        };
        let of = |side, strike, net| found(Standing::Client, &[seen(&option(side, strike), net)]);
        let message = "NSE F&O INDEX 29 Dec 2026 25000 call: 75 sold, which break even at 95, and each is worth 120 when \
                       exercised at 25,120, ₹18,750 lost in all";
        assert_eq!(of(Side::Call, dec!(25000), -75), [(Reason::SoldBelowWorth, message.to_string())]);
        assert_eq!(of(Side::Call, dec!(25025), -75), [], "what came in is just enough");
        assert_eq!(of(Side::Call, dec!(25000), 75), [], "it was bought");
        assert_eq!(of(Side::Put, dec!(25000), -75), []);
        assert_eq!(of(Side::Put, dec!(25300), -75).len(), 1);
    }

    #[test]
    fn e3_without_a_price_of_the_underlying_nobody_can_say_what_an_option_is_worth() {
        let expiry = date(2026, 12, 29);
        let identity = Identity::Option { symbol: "INDEX".into(), expiry, strike: dec!(25000), side: Side::Call };
        let option = contract(identity, Decimal::ONE);
        let unsure = |net| {
            let mut out = Checked::default();
            check(&"C1".into(), Standing::Client, &[Seen { underlying: None, ..seen(&option, net) }], &mut out);
            out.unsure
        };
        assert_eq!((unsure(-1), unsure(1)), (vec![Reason::SoldBelowWorth], vec![]));
    }

    #[test]
    fn r32_somebody_unknown_and_somebody_closed_are_named_when_they_trade() {
        let expiry = date(2026, 12, 29);
        let future = contract(Identity::Future { symbol: "INDEX".into(), expiry }, Decimal::ONE);
        let reasons = |standing, positions: &[Seen<'_>]| {
            found(standing, positions).into_iter().map(|(reason, _)| reason).collect::<Vec<_>>()
        };
        let traded = [seen(&future, 0)];
        assert_eq!(reasons(Standing::Unknown, &traded), [Reason::UnknownClient]);
        assert_eq!(reasons(Standing::Closed, &traded), [Reason::ClosedClient]);
        assert_eq!(reasons(Standing::Client, &traded), []);
        assert_eq!(reasons(Standing::Closed, &[]), []);
    }
}
