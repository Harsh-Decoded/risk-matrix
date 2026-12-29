//! How a figure is written on its way to the screens.

use ::limits::{Alert, BanHolder, BanStanding, BannedBy, IndexPosition, Severity, Usage};
use jiff::Timestamp;
use kernel::Segment;
use positions::{Kind, PositionView};
use reference::{Contract, Identity, Side, Snapshot};
use rpc::live::{self, Greeks, Money, Parts, Position};
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;

/// The whole number of `parts` in an amount. One that does not fit is no amount that anybody has, and stands at the end.
fn in_parts(amount: Decimal, parts: i64) -> i64 {
    let end = if amount.is_sign_negative() { i64::MIN } else { i64::MAX };
    amount.checked_mul(parts.into()).and_then(|a| a.round().to_i64()).unwrap_or(end)
}

pub fn paise(rupees: Decimal) -> i64 {
    in_parts(rupees, 100)
}

pub fn price(price: Decimal) -> i64 {
    in_parts(price, 10_000)
}

fn number(of: Decimal) -> f64 {
    of.to_f64().unwrap_or_default()
}

pub fn contract(segment: Segment, contract: &Contract) -> live::Contract {
    let (strike, side) = match &contract.identity {
        Identity::Option { strike, side: Side::Call, .. } => (price(*strike), "CE"),
        Identity::Option { strike, side: Side::Put, .. } => (price(*strike), "PE"),
        _ => (0, ""),
    };
    let kind = match Kind::of(&contract.identity) {
        Kind::Option => "option",
        Kind::Future => "future",
        Kind::Share => "share",
    };
    live::Contract {
        id: contract.id,
        segment: segment.code().into(),
        underlying: contract.underlying_id,
        kind: kind.into(),
        series: contract.identity.series().unwrap_or_default().into(),
        expiry: contract.identity.expiry().map(|d| d.to_string()).unwrap_or_default(),
        strike,
        side: side.into(),
        lot_size: contract.terms.lot_size,
        multiplier: number(contract.terms.multiplier),
        previous: positions::previous_price(contract).map(|p| price(p.price)),
    }
}

pub fn symbol(underlying: i64, day: &Snapshot) -> String {
    day.underlyings.get(&underlying).map(|u| u.symbol.clone()).unwrap_or_default()
}

pub fn mark(view: &PositionView<'_>) -> live::Mark {
    let greeks = view.mark.greeks.as_ref();
    live::Mark {
        contract: view.contract.id,
        price: view.mark.price.map(|p| price(p.price)),
        price_from: view.mark.price.map(|p| p.from.in_words()).unwrap_or_default().into(),
        volatility: greeks.map(|g| round(g.volatility * 100.0, 100.0)),
        volatility_from: greeks.map(|g| g.volatility_from.words()).unwrap_or_default().into(),
    }
}

/// So that a change nobody could see is no change.
fn round(figure: f64, parts: f64) -> f64 {
    (figure * parts).round() / parts
}

pub fn position(view: &PositionView<'_>) -> Position {
    let (holding, figures) = (view.holding, view.figures);
    Position {
        contract: view.contract.id,
        carried: holding.carried,
        bought: holding.bought,
        sold: holding.sold,
        average: view.average().map(price),
        in_doubt: figures.in_doubt,
        money: figures.money.map(|m| Money {
            day_mtm: paise(m.day_mtm),
            trades_mtm: paise(m.trades_mtm),
            month_mtm: paise(m.month_mtm),
            bought: paise(m.bought),
            sold: paise(m.sold),
            cost: paise(m.cost),
            value: paise(m.value),
            exposure: paise(m.exposure),
        }),
        greeks: figures.sensitivity.map(|s| Greeks {
            delta: round(number(s.delta), 100.0),
            gamma: round(number(s.gamma), 10_000.0),
            theta: round(number(s.theta), 100.0),
            vega: round(number(s.vega), 100.0),
        }),
    }
}

pub fn parts(of: &margin::Parts, total: Decimal) -> Parts {
    Parts {
        total: paise(total),
        span: paise(of.span),
        exposure: paise(of.exposure),
        additional: paise(of.additional),
        tender: paise(of.tender),
        cash: paise(of.cash),
        delivery: paise(of.delivery),
    }
}

/// Of every segment whose margins need such a file, in the exchanges' order.
pub fn margin_files(basis: &margin::Basis) -> live::MarginFiles {
    let needs_one = |s: &Segment| !matches!(s, Segment::NseCash | Segment::BseCash);
    let file = |segment: Segment| {
        let file = basis.segments.get(&segment)?.file.as_ref();
        let name = file.map(|f| f.name.to_string()).unwrap_or_default();
        Some(live::MarginFile { segment: segment.code().into(), name, old: file.is_some_and(|f| f.is_old) })
    };
    live::MarginFiles { all: Segment::ALL.into_iter().filter(needs_one).filter_map(file).collect() }
}

pub fn peak(of: &margin::Peak) -> live::Peak {
    live::Peak { margin: paise(of.margin), at: of.at.as_millisecond(), complete: of.is_complete }
}

pub fn usage(of: &Usage, about: String) -> live::Usage {
    live::Usage {
        limited: of.limited.code().into(),
        about,
        figure: of.figure.map(|f| round(number(f), 100.0)),
        limit: number(of.limit),
        share: of.share().map(|s| round(number(s), 10.0)),
        severity: of.severity.map(Severity::code).unwrap_or_default().into(),
    }
}

pub fn alert(of: &Alert, about: String) -> live::Alert {
    live::Alert {
        number: of.number,
        who: of.subject.who.to_string(),
        severity: of.severity.code().into(),
        reason: of.subject.reason.code().into(),
        about,
        message: of.message.clone(),
        raised_at: of.raised_at.as_millisecond(),
        breached_at: of.breached_at.map(Timestamp::as_millisecond),
    }
}

pub fn bans(of: &BanStanding) -> live::Bans {
    let holder = |BanHolder { who, result, cost }: &BanHolder| live::BanHolder {
        who: who.to_string(),
        allowed: round(number(result.base), 100.0),
        now: round(number(result.now), 100.0),
        over: round(number(result.over), 100.0),
        changed_side: result.changed_side(),
        value: cost.map(|c| paise(c.value)),
        penalty: cost.and_then(|c| c.penalty).map(paise),
        estimated: count(result.estimated),
        unknown: count(result.unknown),
    };
    let stocks = of.banned.iter().map(|stock| live::BannedStock {
        symbol: stock.symbol.to_string(),
        by_the_desk: stock.by == BannedBy::Desk,
        holders: stock.holders.iter().map(holder).collect(),
    });
    let near = of
        .near
        .iter()
        .map(|(symbol, share)| live::NearBan { symbol: symbol.clone(), share: round(number(*share), 100.0) });
    live::Bans { known: true, stocks: stocks.collect(), near: near.collect() }
}

fn count(of: usize) -> i64 {
    i64::try_from(of).unwrap_or(i64::MAX)
}

pub fn index_position(of: &IndexPosition) -> live::IndexPosition {
    let sides = of.sides.iter().map(|usage| live::IndexUsage {
        side: usage.side.code().into(),
        value: paise(usage.value),
        limit: paise(usage.limit),
        value_at_the_end: paise(usage.value_at_the_end),
        limit_at_the_end: paise(usage.limit_at_the_end),
        severity: usage.severity.map(Severity::code).unwrap_or_default().into(),
    });
    live::IndexPosition {
        who: of.who.to_string(),
        symbol: of.symbol.to_string(),
        price: of.price.map(price),
        long: round(number(of.long), 100.0),
        short: round(number(of.short), 100.0),
        is_estimate: of.is_estimate,
        sides: sides.collect(),
    }
}
