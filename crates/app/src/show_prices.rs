//! The command that prints the prices core holds for a name, and core's answer to it.

use std::cmp::Ordering;
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use jiff::Timestamp;
use jiff::civil::Date;
use kernel::Segment;
use market_data::{CurrentMarket, Market};
use positions::previous_price;
use reference::{Contract, Identity, Side};
use rpc::prices::{FindQuotesRequest, FindQuotesResponse, Greeks, ListedQuote, PriceSource, Quote, find_quotes};

use crate::node::Role;
use crate::settings::Installation;
use crate::table::in_columns;

/// What core answers.
pub struct Answers(pub CurrentMarket);

impl Answers {
    fn market(&self) -> Result<Arc<Market>, String> {
        self.0.borrow().clone().ok_or_else(|| "no trading day is loaded".into())
    }
}

impl PriceSource for Answers {
    fn find(&self, request: &FindQuotesRequest) -> Result<FindQuotesResponse, String> {
        let expiry = request.expiry.as_deref().map(str::parse::<Date>).transpose().map_err(|e| e.to_string())?;
        answer(&*self.market()?, &request.symbol, expiry, Timestamp::now())
    }

    fn list(&self, contracts: &[i64]) -> Result<Vec<ListedQuote>, String> {
        Ok(listed(&*self.market()?, contracts, Timestamp::now()))
    }
}

/// Without the contracts that the day does not have.
fn listed(market: &Market, contracts: &[i64], now: Timestamp) -> Vec<ListedQuote> {
    let found: Vec<(Segment, &Contract)> = contracts.iter().filter_map(|id| market.contract(*id)).collect();
    let quotes = market.look(found.iter().map(|(_, contract)| contract.id), now);
    let line = |((segment, contract), quote): (&(Segment, &Contract), market_data::Quote)| ListedQuote {
        contract: contract.id,
        previous: previous_price(contract).map(|found| found.price.to_string()),
        traded_at: market.traded_at(contract.id).map(Timestamp::as_millisecond),
        underlying: market.spot(contract.underlying_id).map(|price| price.to_string()),
        quote: Some(on_the_wire(*segment, contract, &quote)),
    };
    found.iter().zip(quotes).map(line).collect()
}

fn answer(market: &Market, symbol: &str, expiry: Option<Date>, now: Timestamp) -> Result<FindQuotesResponse, String> {
    let mut found: Vec<(Segment, &Contract)> = market
        .day()
        .days
        .iter()
        .flat_map(|(segment, day)| day.contracts().iter().map(|contract| (*segment, contract)))
        .filter(|(_, c)| c.identity.symbol().eq_ignore_ascii_case(symbol) && c.identity.expiry() == expiry)
        .collect();
    let Some((_, first)) = found.first() else {
        return Err(match expiry {
            Some(day) => format!("the loaded day has no contract of {symbol} that expires on {day}"),
            None => format!("the loaded day has no share {symbol}"),
        });
    };
    let underlying = market.spot(first.underlying_id).map(|price| price.to_string());
    found.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| by_strike(&a.1.identity, &b.1.identity)));
    let quotes = market.look(found.iter().map(|(_, contract)| contract.id), now);
    let quotes = found.iter().zip(quotes).map(|((segment, contract), quote)| on_the_wire(*segment, contract, &quote));
    Ok(FindQuotesResponse { quotes: quotes.collect(), underlying })
}

fn on_the_wire(segment: Segment, contract: &Contract, quote: &market_data::Quote) -> Quote {
    Quote {
        segment: segment.to_string(),
        contract: contract_in_words(&contract.identity),
        last: quote.last.map(|p| p.to_string()),
        traded_today: quote.traded_today,
        official_close: quote.official_close.map(|p| p.to_string()),
        greeks: quote.greeks.map(|g| Greeks {
            volatility: g.volatility,
            volatility_from: g.volatility_from.words().into(),
            underlying_traded_today: g.underlying_traded_today,
            delta: g.delta,
            gamma: g.gamma,
            theta: g.theta,
            vega: g.vega,
            theoretical: format!("{:.4}", g.theoretical),
        }),
        no_greeks: quote.no_greeks.map(|why| why.words().into()),
    }
}

fn by_strike(a: &Identity, b: &Identity) -> Ordering {
    match (a, b) {
        (Identity::Option { strike: a, side: of_a, .. }, Identity::Option { strike: b, side: of_b, .. }) => {
            a.cmp(b).then((*of_a == Side::Put).cmp(&(*of_b == Side::Put)))
        }
        (Identity::Option { .. }, _) => Ordering::Greater,
        (_, Identity::Option { .. }) => Ordering::Less,
        _ => a.series().cmp(&b.series()),
    }
}

pub fn contract_in_words(identity: &Identity) -> String {
    match identity {
        Identity::Cash { series, .. } => series.as_ref().map_or_else(|| "share".into(), |s| format!("share {s}")),
        Identity::Future { .. } => "future".into(),
        Identity::Option { strike, side: Side::Call, .. } => format!("{strike} call"),
        Identity::Option { strike, side: Side::Put, .. } => format!("{strike} put"),
    }
}

/// The command.
pub async fn print(site: &Installation, symbol: String, expiry: Option<Date>) -> Result<ExitCode> {
    let core = rpc::channel(site.paths.socket(Role::Core.name()));
    let request = FindQuotesRequest { symbol, expiry: expiry.map(|day| day.to_string()) };
    let answer = find_quotes(core, request).await.map_err(|problem| anyhow!("core: {problem}"))?;
    print!("{}", table(&answer));
    Ok(ExitCode::SUCCESS)
}

const TITLES: [&str; 12] = [
    "Segment",
    "Contract",
    "Last",
    "Traded",
    "Official close",
    "Volatility",
    "From",
    "Delta",
    "Gamma",
    "Theta",
    "Vega",
    "Theoretical",
];

/// Texts stand left in these columns, numbers right in all others.
const TEXTS: [usize; 4] = [0, 1, 3, 6];

fn table(answer: &FindQuotesResponse) -> String {
    let first = match &answer.underlying {
        Some(price) => format!("Underlying {price}\n"),
        None => "The underlying has no price today\n".into(),
    };
    first + &in_columns(TITLES, &TEXTS, answer.quotes.iter().map(line))
}

fn line(quote: &Quote) -> [String; 12] {
    let traded = match (&quote.last, quote.traded_today) {
        (None, _) => "",
        (Some(_), true) => "today",
        (Some(_), false) => "earlier",
    };
    let mut out = <[String; 12]>::default();
    out[0].clone_from(&quote.segment);
    out[1].clone_from(&quote.contract);
    out[2] = quote.last.clone().unwrap_or_default();
    out[3] = traded.into();
    out[4] = quote.official_close.clone().unwrap_or_default();
    if let Some(g) = &quote.greeks {
        let measured = if g.underlying_traded_today { "" } else { ", underlying as of yesterday" };
        out[5] = format!("{:.2}%", g.volatility * 100.0);
        out[6] = format!("{}{measured}", g.volatility_from);
        out[7] = format!("{:.4}", g.delta);
        out[8] = format!("{:.6}", g.gamma);
        out[9] = format!("{:.4}", g.theta);
        out[10] = format!("{:.4}", g.vega);
        out[11].clone_from(&g.theoretical);
    } else if let Some(why) = &quote.no_greeks {
        out[6].clone_from(why);
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use jiff::civil::date;
    use kernel::ist;
    use market_data::{Mark, News};
    use reference::{ClosingPrices, DayState, SegmentDay, Snapshot, Terms, Underlying, UnderlyingKind};
    use rust_decimal::{Decimal, dec};

    use super::*;

    const EXPIRY: Date = Date::constant(2027, 1, 25);

    fn contract(id: i64, identity: Identity) -> Contract {
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 65,
            multiplier: dec!(1),
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        Contract { id, identity, terms, underlying_id: 1, closing: None }
    }

    fn option(id: i64, strike: Decimal, side: Side) -> Contract {
        contract(id, Identity::Option { symbol: "NIFTY".into(), expiry: EXPIRY, strike, side })
    }

    #[test]
    fn a_name_and_an_expiry_give_its_future_and_options_by_strike() {
        let today = date(2026, 12, 29);
        let contracts = vec![
            option(4, dec!(24100), Side::Call),
            option(3, dec!(24000), Side::Put),
            option(2, dec!(24000), Side::Call),
            Contract {
                closing: Some(ClosingPrices { settlement: Some(dec!(23990)), ..ClosingPrices::default() }),
                ..contract(1, Identity::Future { symbol: "NIFTY".into(), expiry: EXPIRY })
            },
            contract(5, Identity::Future { symbol: "NIFTY".into(), expiry: date(2027, 2, 23) }),
        ];
        let nifty = Underlying { kind: UnderlyingKind::Index, symbol: "NIFTY".into(), isin: None };
        let market = Market::new(Arc::new(Snapshot {
            days: HashMap::from([(Segment::NseFo, SegmentDay::new(today, DayState::Ready, contracts))]),
            underlyings: HashMap::from([(1, nifty)]),
            ..Snapshot::default()
        }));
        let now = ist::at(today, 10, 0);
        for (token, price) in [(1, dec!(24050)), (2, dec!(350.5))] {
            let mark = Mark::Time(now.as_nanosecond().try_into().unwrap());
            market.take(Segment::NseFo, &News::Trade { token, price, mark }, now);
        }

        let answer = answer(&market, "nifty", Some(EXPIRY), now).unwrap();
        let text = table(&answer);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 6, "{text}");
        assert!(lines[2].contains("future") && lines[2].contains("24050  today"), "{text}");
        assert!(lines[3].contains("24000 call") && lines[3].contains("last trade     0.5312"), "{text}");
        assert!(lines[4].contains("24000 put") && lines[4].contains("at the money  -0.4688"), "{text}");
        assert!(lines[5].contains("24100 call"), "{text}");
        assert!(super::answer(&market, "NIFTY", None, now).unwrap_err().contains("no share NIFTY"));

        let listed = listed(&market, &[2, 99, 1], now);
        assert_eq!(listed.iter().map(|q| q.contract).collect::<Vec<_>>(), [2, 1], "the day does not have 99");
        assert_eq!(listed[0].traded_at, Some(now.as_millisecond()));
        assert_eq!((&listed[0].previous, &listed[1].previous), (&None, &Some("23990".into())));
        let last = |at: usize| listed[at].quote.as_ref().and_then(|q| q.last.as_deref());
        assert_eq!((last(0), last(1)), (Some("350.5"), Some("24050")));
    }
}
