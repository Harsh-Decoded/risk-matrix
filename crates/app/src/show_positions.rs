//! The command that prints what a client holds and gained, and core's answer to it.

use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use positions::{Figures, Kind, Live, PositionView, Positions, Sensitivity, TotalOf, Totals};
use reference::{Identity, Snapshot, in_words};
use rpc::positions::{
    Booked, FindClientRequest, FindClientResponse, Greeks, Money, Position, PositionSource, Total, find_client,
};

use crate::node::Role;
use crate::settings::Installation;
use crate::show_prices::contract_in_words;
use crate::table::in_columns;

/// What core answers.
pub fn source(positions: Arc<Positions>) -> PositionSource {
    Arc::new(move |request| {
        let answer = positions.read(|live| answer(live, &request.code));
        answer.ok_or("there are no positions, the command status says why")?
    })
}

fn answer(live: &Live, code: &str) -> Result<FindClientResponse, String> {
    let (code, day) = (&*code.trim().to_uppercase(), live.day().to_string());
    let missing_sources = live.book().missing_sources.clone();
    let Some(client) = live.client(code) else {
        let account = account_total(live, code).ok_or_else(|| format!("nothing is known of {code} today"))?;
        let totals = vec![account];
        return Ok(FindClientResponse {
            day,
            complete: true,
            totals,
            missing_sources,
            ..FindClientResponse::default()
        });
    };
    let name = &*client.client;
    let totals = live.totals_of(name).into_iter().map(|(of, t)| total(live.snapshot(), of, t));
    let account = live.snapshot().clients.iter().find(|c| c.code == name).and_then(|c| c.broker_account.as_deref());
    Ok(FindClientResponse {
        client: Some(name.into()),
        day,
        pending: client.pending,
        complete: client.complete,
        missing_sources,
        positions: live.positions_of(name).iter().map(position).collect(),
        totals: totals.chain(account.and_then(|a| account_total(live, a))).collect(),
        booked: live
            .booked_of(name)
            .iter()
            .map(|b| Booked { contract: b.contract.clone(), amount: b.amount.to_string() })
            .collect(),
    })
}

fn account_total(live: &Live, account: &str) -> Option<Total> {
    let of = TotalOf::BrokerAccount(account.into());
    live.total(&of).map(|t| total(live.snapshot(), &of, t))
}

fn position(view: &PositionView<'_>) -> Position {
    let (holding, figures): (_, &Figures) = (view.holding, view.figures);
    Position {
        segment: view.segment.to_string(),
        contract: full_name(&view.contract.identity),
        carried: holding.carried,
        bought: holding.bought,
        sold: holding.sold,
        average: view.average().map(|a| a.round_dp(4).normalize().to_string()),
        price: figures.price.map(|p| p.price.normalize().to_string()),
        price_from: figures.price.map_or_else(String::new, |p| p.from.in_words().into()),
        in_doubt: figures.in_doubt,
        money: figures.money.as_ref().map(money),
        greeks: figures.sensitivity.as_ref().map(greeks),
    }
}

pub fn full_name(identity: &Identity) -> String {
    let expiry = identity.expiry().map_or_else(String::new, |day| format!(" {}", in_words(day)));
    format!("{}{expiry} {}", identity.symbol(), contract_in_words(identity))
}

fn total(day: &Snapshot, of: &TotalOf, total: &Totals) -> Total {
    Total {
        of: match of {
            TotalOf::Client(_) => "everything".into(),
            TotalOf::Segment(_, segment) => segment.to_string(),
            TotalOf::Kind(_, Kind::Option) => "options".into(),
            TotalOf::Kind(_, Kind::Future) => "futures".into(),
            TotalOf::Kind(_, Kind::Share) => "shares".into(),
            TotalOf::Underlying(_, id) => {
                format!("on {}", day.underlyings.get(id).map_or("an unknown underlying", |u| &u.symbol))
            }
            TotalOf::BrokerAccount(account) => format!("broker account {account}"),
        },
        money: Some(money(&total.money)),
        greeks: Some(greeks(&total.sensitivity)),
        in_doubt: total.in_doubt,
        without_greeks: total.without_greeks,
    }
}

fn money(m: &positions::Money) -> Money {
    let text = |amount: rust_decimal::Decimal| format!("{amount:.2}");
    Money {
        day_mtm: text(m.day_mtm),
        trades_mtm: text(m.trades_mtm),
        month_mtm: text(m.month_mtm),
        bought: text(m.bought),
        sold: text(m.sold),
        cost: text(m.cost),
        value: text(m.value),
        exposure: text(m.exposure),
    }
}

fn greeks(s: &Sensitivity) -> Greeks {
    Greeks {
        delta: format!("{:.2}", s.delta),
        gamma: format!("{:.4}", s.gamma),
        theta: format!("{:.2}", s.theta),
        vega: format!("{:.2}", s.vega),
    }
}

/// The command.
pub async fn print(site: &Installation, code: String) -> Result<ExitCode> {
    let core = rpc::channel(site.paths.socket(Role::Core.name()));
    let answer = find_client(core, FindClientRequest { code }).await.map_err(|problem| anyhow!("core: {problem}"))?;
    print!("{}", text(&answer));
    Ok(ExitCode::SUCCESS)
}

fn text(answer: &FindClientResponse) -> String {
    let day = answer.day.parse().map_or_else(|_| answer.day.clone(), in_words);
    let mut out = match &answer.client {
        Some(client) => format!("Client {client}, {day}\n"),
        None => format!("{day}\n"),
    };
    if !answer.missing_sources.is_empty() {
        let sources = answer.missing_sources.join(", ");
        out += &format!("Trades can be missing: the file of {sources} cannot be read, see the command status.\n");
    }
    if answer.client.is_some() {
        if answer.pending {
            out += "No client in the list has this code.\n";
        }
        if !answer.complete {
            out += "Something is missing: some lines have no contract that is known, see the command left-out.\n";
        }
        out += &format!("\nPositions\n{}", in_columns(POSITIONS, &[0, 1, 8], answer.positions.iter().map(row)));
    }
    out += &format!("\nTotals in rupees\n{}", in_columns(TOTALS, &[0, 13], answer.totals.iter().map(total_row)));
    if !answer.booked.is_empty() {
        let rows = answer.booked.iter().map(|b| [b.contract.clone(), b.amount.clone()]);
        out += &format!("\nBooked this month in expired contracts\n{}", in_columns(["Contract", "Amount"], &[0], rows));
    }
    out
}

const POSITIONS: [&str; 16] = [
    "Segment",
    "Contract",
    "Carried",
    "Bought",
    "Sold",
    "Net",
    "Average",
    "Price",
    "Price from",
    "Day MTM",
    "Trades MTM",
    "Month MTM",
    "Value",
    "Delta",
    "Theta",
    "Vega",
];

fn row(p: &Position) -> [String; 16] {
    let m = p.money.clone().unwrap_or_default();
    let g = p.greeks.clone().unwrap_or_default();
    [
        p.segment.clone(),
        p.contract.clone(),
        p.carried.to_string(),
        p.bought.to_string(),
        p.sold.to_string(),
        (p.carried + p.bought - p.sold).to_string(),
        p.average.clone().unwrap_or_default(),
        p.price.clone().unwrap_or_default(),
        if p.in_doubt { format!("{} (look at this)", p.price_from) } else { p.price_from.clone() },
        m.day_mtm,
        m.trades_mtm,
        m.month_mtm,
        m.value,
        g.delta,
        g.theta,
        g.vega,
    ]
}

const TOTALS: [&str; 14] = [
    "Of",
    "Day MTM",
    "Trades MTM",
    "Month MTM",
    "Bought",
    "Sold",
    "Cost",
    "Value",
    "Exposure",
    "Delta",
    "Gamma",
    "Theta",
    "Vega",
    "Missing",
];

fn total_row(t: &Total) -> [String; 14] {
    let m = t.money.clone().unwrap_or_default();
    let g = t.greeks.clone().unwrap_or_default();
    let missing = [(t.in_doubt, "without a price or a rate"), (t.without_greeks, "without Greeks")];
    let missing = missing.iter().filter(|(n, _)| *n > 0).map(|(n, what)| format!("{n} {what}")).collect::<Vec<_>>();
    [
        t.of.clone(),
        m.day_mtm,
        m.trades_mtm,
        m.month_mtm,
        m.bought,
        m.sold,
        m.cost,
        m.value,
        m.exposure,
        g.delta,
        g.gamma,
        g.theta,
        g.vega,
        missing.join(", "),
    ]
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use jiff::civil::date;
    use kernel::Segment;
    use positions::{Opening, OpeningLine};
    use reference::{Client, ClientStatus, ClosingPrices, Contract, DayState, SegmentDay, Terms};
    use reference::{TradeId, Underlying, UnderlyingKind};
    use rust_decimal::{Decimal, dec};
    use trades::{Side, Standing, TradeChange};

    use super::*;

    /// The worked example of the brief: 100 carried that cost 190, 50 bought at 204 and 30 sold at 207. There is no price
    /// of today, so the settlement price of the day before counts.
    fn live() -> Live {
        let today = date(2026, 12, 29);
        let terms = Terms {
            token: 1,
            name: None,
            lot_size: 10,
            multiplier: dec!(1),
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        let contract = Contract {
            id: 1,
            identity: Identity::Future { symbol: "XYZ".into(), expiry: date(2027, 1, 25) },
            terms,
            underlying_id: 1,
            closing: Some(ClosingPrices { settlement: Some(dec!(200)), ..ClosingPrices::default() }),
        };
        let client = Client {
            code: "C1".into(),
            name: "Made up".into(),
            status: ClientStatus::Open,
            pan: None,
            broker_account: Some("A1".into()),
            trade_ids: vec![TradeId::everywhere("T1")],
        };
        let underlying = Underlying { kind: UnderlyingKind::Share, symbol: "XYZ".into(), isin: None };
        let day = Arc::new(Snapshot {
            days: HashMap::from([(Segment::NseFo, SegmentDay::new(today, DayState::Ready, vec![contract]))]),
            underlyings: HashMap::from([(1, underlying)]),
            clients: vec![client],
            ..Snapshot::default()
        });
        let opening = Opening {
            day: today,
            lines: vec![OpeningLine { client: "C1".into(), contract: 1, quantity: 100, cost: dec!(19000) }],
            booked: vec![positions::Booked {
                client: "C1".into(),
                segment: None,
                contract: "OLD".into(),
                amount: dec!(5),
            }],
            unrecognised: vec![],
        };
        let trade = |id, trade_id: &str, side, quantity, price| TradeChange {
            number: id,
            id,
            day: today,
            contract: 1,
            trade_id: trade_id.into(),
            side,
            quantity,
            price,
            standing: Standing::Counts,
        };
        let trades = [
            trade(1, "T1", Side::Buy, 50, dec!(204)),
            trade(2, "T1", Side::Sell, 30, dec!(207)),
            trade(3, "T9", Side::Buy, 10, dec!(201)),
        ];
        Live::new(day, &opening, &trades, &trades::Gaps::default(), None)
    }

    #[test]
    fn a_client_is_found_by_its_code_and_by_an_id_it_trades_under() {
        let live = live();
        for code in ["C1", "T1", "t1"] {
            let answer = answer(&live, code).unwrap();
            assert_eq!((answer.client.as_deref(), answer.pending, answer.complete), (Some("C1"), false, true));
            let text = text(&answer);
            let line = |start: &str| {
                let line = text.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("{start} in\n{text}"));
                line.split_whitespace().collect::<Vec<_>>().join(" ")
            };
            let expected =
                "NSE F&O XYZ 25 Jan 2027 future 100 50 30 120 191.5833 200 previous settlement 10.00 10.00 1010.00";
            assert!(line("NSE F&O  XYZ").starts_with(expected), "{text}");
            let everything = "everything 10.00 10.00 1015.00 10200.00 6210.00 22990.00 24000.00 24000.00 120.00";
            assert!(line("everything").starts_with(everything), "{text}");
            for total in ["NSE F&O   ", "futures", "on XYZ", "broker account A1"] {
                assert!(line(total).contains(" 10.00 10.00 "), "{text}");
            }
            assert_eq!(line("OLD"), "OLD 5");
        }
    }

    #[test]
    fn t6_a_trade_id_without_a_client_is_shown_under_its_own_name() {
        let answer = answer(&live(), "T9").unwrap();
        assert_eq!((answer.client.as_deref(), answer.pending), (Some("T9"), true));
        assert!(text(&answer).contains("No client in the list has this code."));
    }

    #[test]
    fn e1_a_source_that_cannot_be_read_is_named_for_everybody() {
        let mut live = live();
        live.apply(&[], &trades::Gaps { sources: vec!["One".into()], ..trades::Gaps::default() });
        for code in ["C1", "A1"] {
            let text = text(&answer(&live, code).unwrap());
            assert!(text.contains("\nTrades can be missing: the file of One cannot be read"), "{text}");
        }
    }

    #[test]
    fn a_broker_account_has_totals_only_and_an_unknown_code_is_refused() {
        let live = live();
        let account = answer(&live, "A1").unwrap();
        assert_eq!((account.client.as_deref(), account.totals.len()), (None, 1));
        assert!(text(&account).starts_with("29 Dec 2026\n\nTotals in rupees\n"));
        assert_eq!(answer(&live, "nobody").unwrap_err(), "nothing is known of NOBODY today");
    }
}
