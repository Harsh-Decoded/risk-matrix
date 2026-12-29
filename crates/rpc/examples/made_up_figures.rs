//! Stands in for the program in the role `core`, so that somebody who works on the screens sees live figures without
//! exchange files: `cargo run -p rpc --example made_up_figures -- FOLDER/run/app/core.sock [CLIENTS] [POSITIONS]`.
//! Everything is made up, moves every second, and fits together: the MTM follows the prices, the margin the positions.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use jiff::{Timestamp, ToSpan};
use kernel::{Check, NodeStatus, State as Condition};
use rpc::live::{
    Account, Accounts, Alert, Alerts, BanHolder, BannedStock, Bans, Client, Contract, ContractMargin, Funds, Greeks,
    IndexOptions, IndexPosition, IndexUsage, Margin, MarginFile, MarginFiles, Mark, Money, NearBan, Parts, Peak,
    Position, SegmentMargin, State, Underlying, UnderlyingMargin, Update, Usage,
};
use rpc::margins::{Delivery, LotMargin, LotSide, MarginSource};
use rpc::prices::{self, FindQuotesRequest, FindQuotesResponse, ListedQuote, PriceSource, Quote};
use rpc::scenarios::{ContractGains, FindGainsRequest, FindGainsResponse, Shock};
use tokio::sync::mpsc::Sender;

/// Prices are in ten-thousandths of a rupee, and this many are one paisa.
const PRICE_PARTS: i64 = 100;
/// Paise in a lakh of rupees.
const LAKH: i64 = 10_000_000;
const SYMBOLS: [(&str, i64); 8] = [
    ("NIFTY", 24_000),
    ("BANKNIFTY", 52_000),
    ("ALPHA", 1_250),
    ("BETA", 640),
    ("GAMMA", 3_100),
    ("DELTA", 88),
    ("OMEGA", 7_400),
    ("SIGMA", 415),
];
const STRIKES: i64 = 10;
/// Those that the exchange and the desk have banned, and one that is close to it.
const BANNED: [(&str, bool); 2] = [("ALPHA", false), ("DELTA", true)];
const NEAR_A_BAN: &str = "SIGMA";
const ACCOUNTS: [&str; 3] = ["ACC1", "ACC2", "ACC3"];
const ACCOUNT_MARGIN: i64 = 90 * LAKH;
/// So low that some are over them.
const INDEX_LIMIT: i64 = 60 * LAKH;

/// Numbers that look random and are the same in every run.
#[derive(Clone)]
struct Dice(u64);

impl Dice {
    fn below(&mut self, end: i64) -> i64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % end.unsigned_abs().max(1)).cast_signed()
    }

    fn between(&mut self, from: i64, to: i64) -> i64 {
        from + self.below(to - from + 1)
    }
}

#[derive(Clone)]
struct Held {
    contract: usize,
    carried: i64,
    bought: i64,
    sold: i64,
    average: i64,
}

#[derive(Clone)]
struct Desk {
    dice: Dice,
    prices: Vec<i64>,
    contracts: Vec<Contract>,
    clients: Vec<Vec<Held>>,
}

impl Desk {
    fn new(clients: i64, positions: i64) -> Self {
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        let expiry = kernel::ist::now().date().checked_add(7.days()).unwrap().to_string();
        let mut contracts = Vec::new();
        for (number, (_, price)) in SYMBOLS.iter().enumerate() {
            let step = (price / 50).max(1);
            let mut add = |kind: &str, strike: i64, side: &str| {
                contracts.push(Contract {
                    id: i64::try_from(contracts.len()).unwrap() + 1,
                    segment: if kind == "share" { "NSECM" } else { "NSEFO" }.into(),
                    underlying: i64::try_from(number).unwrap() + 1,
                    kind: kind.into(),
                    series: if kind == "share" { "EQ" } else { "" }.into(),
                    expiry: if kind == "share" { String::new() } else { expiry.clone() },
                    strike: strike * 10_000,
                    side: side.into(),
                    lot_size: if kind == "share" { 1 } else { 50 },
                    multiplier: 1.0,
                    previous: None,
                });
            };
            add("future", 0, "");
            add("share", 0, "");
            for i in -STRIKES..=STRIKES {
                add("option", price + i * step, "CE");
                add("option", price + i * step, "PE");
            }
        }
        let prices: Vec<i64> = SYMBOLS.iter().map(|(_, price)| price * 10_000).collect();
        for contract in &mut contracts {
            contract.previous = Some(worth(contract, &prices).0);
        }
        let count = contracts.len();
        let mut clients: Vec<Vec<Held>> = (0..clients)
            .map(|_| (0..positions).map(|_| new_position(&mut dice, &contracts, count)).collect())
            .map(|list: Vec<Held>| list.into_iter().map(|h| (h.contract, h)).collect::<BTreeMap<_, _>>())
            .map(|list| list.into_values().collect())
            .collect();
        // one has funds only
        clients.push(Vec::new());
        Self { dice, prices, contracts, clients }
    }

    fn move_prices(&mut self) {
        for price in &mut self.prices {
            *price += *price / 20_000 * self.dice.between(-10, 10);
        }
        for held in self.clients.iter_mut().flatten() {
            if self.dice.below(400) == 0 {
                held.bought += self.contracts[held.contract].lot_size;
            }
        }
    }

    fn picture(&self, whole: bool) -> Update {
        let marks = self.contracts.iter().map(|c| Mark {
            contract: c.id,
            price: Some(worth(c, &self.prices).0),
            price_from: if c.id % 9 == 0 { "theoretical" } else { "last trade" }.into(),
            volatility: (c.kind == "option").then_some(14.5),
            volatility_from: "last trade".into(),
        });
        let underlyings = SYMBOLS.iter().zip(&self.prices).enumerate().map(|(i, ((symbol, _), price))| Underlying {
            id: i64::try_from(i).unwrap() + 1,
            symbol: (*symbol).into(),
            price: Some(*price),
        });
        let clients: Vec<Client> = self.clients.iter().enumerate().map(|(i, held)| self.client(i, held)).collect();
        let now = Timestamp::now();
        let accounts = Accounts {
            all: (0..)
                .zip(ACCOUNTS)
                .map(|(i, code)| Account {
                    code: code.into(),
                    margin: ACCOUNT_MARGIN,
                    complete: true,
                    saved_by_netting: 5 * LAKH * i,
                    saved_by_cross_margin: LAKH,
                })
                .collect(),
        };
        Update {
            whole,
            day: kernel::ist::now().date().to_string(),
            at: now.as_millisecond(),
            missing_sources: Vec::new(),
            contracts: if whole { self.contracts.clone() } else { Vec::new() },
            underlyings: underlyings.collect(),
            marks: marks.collect(),
            alerts: Some(Alerts { open: alerts(&clients, now) }),
            clients,
            accounts: whole.then_some(accounts),
            bans: Some(self.bans()),
            index_options: Some(self.index_options()),
            margin_files: whole.then(margin_files),
        }
    }

    /// What a client has in one symbol, counted in futures: brought into the day, now, and now without futures as long
    /// and short side.
    #[allow(clippy::cast_precision_loss)]
    fn in_futures(&self, held: &[Held], symbol: usize) -> (f64, f64, f64, f64) {
        let mut out = (0.0, 0.0, 0.0, 0.0);
        for h in held {
            let contract = &self.contracts[h.contract];
            if usize::try_from(contract.underlying).unwrap() != symbol + 1 || contract.kind == "share" {
                continue;
            }
            let delta = worth(contract, &self.prices).1 as f64 / 100.0;
            let now = (h.carried + h.bought - h.sold) as f64 * delta;
            out.0 += h.carried as f64 * delta;
            out.1 += now;
            if contract.kind == "option" {
                out.2 += now.max(0.0);
                out.3 -= now.min(0.0);
            }
        }
        out
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn bans(&self) -> Bans {
        let stock = |(symbol, by_the_desk): (&str, bool)| {
            let at = SYMBOLS.iter().position(|(s, _)| *s == symbol).unwrap();
            let holder = |(number, held): (usize, &Vec<Held>)| {
                let (allowed, now, ..) = self.in_futures(held, at);
                let changed_side = allowed * now < 0.0;
                let over = if changed_side { now.abs() } else { (now.abs() - allowed.abs()).max(0.0) };
                let value = (over * self.prices[at] as f64 / PRICE_PARTS as f64) as i64;
                let is_violation = over > 0.0;
                (now != 0.0).then(|| BanHolder {
                    who: format!("C{:04}", number + 1),
                    allowed,
                    now,
                    over,
                    changed_side,
                    value: is_violation.then_some(value),
                    penalty: (is_violation && !by_the_desk).then(|| (value / 100).clamp(LAKH / 20, LAKH)),
                    estimated: i64::from(number % 7 == 0),
                    unknown: i64::from(number % 31 == 0),
                })
            };
            let holders = self.clients.iter().enumerate().filter_map(holder).collect();
            BannedStock { symbol: symbol.into(), by_the_desk, holders }
        };
        let near = vec![NearBan { symbol: NEAR_A_BAN.into(), share: 91.37 }];
        Bans { known: true, stocks: BANNED.into_iter().map(stock).collect(), near }
    }

    #[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
    fn index_options(&self) -> IndexOptions {
        let mut all = Vec::new();
        for (number, held) in self.clients.iter().enumerate() {
            for (at, price) in self.prices.iter().enumerate().take(2) {
                let (_, _, long, short) = self.in_futures(held, at);
                if long + short == 0.0 {
                    continue;
                }
                let usage = |side: &str, count: f64, limit: i64| {
                    let value = (count * *price as f64 / PRICE_PARTS as f64) as i64;
                    let severity = match value * 10 / limit {
                        10.. => "breach",
                        8.. => "warning",
                        _ => "",
                    };
                    IndexUsage {
                        side: side.into(),
                        value,
                        limit,
                        value_at_the_end: value * 3 / 4,
                        limit_at_the_end: limit,
                        severity: severity.into(),
                    }
                };
                all.push(IndexPosition {
                    who: format!("C{:04}", number + 1),
                    symbol: SYMBOLS[at].0.into(),
                    price: Some(*price),
                    long,
                    short,
                    is_estimate: at == 1,
                    sides: vec![
                        usage("net", (long - short).abs(), INDEX_LIMIT),
                        usage("long", long, 2 * INDEX_LIMIT),
                        usage("short", short, 2 * INDEX_LIMIT),
                    ],
                });
            }
        }
        IndexOptions { known: true, all }
    }

    fn client(&self, number: usize, held: &[Held]) -> Client {
        let positions: Vec<Position> =
            held.iter().map(|h| position(h, &self.contracts[h.contract], &self.prices)).collect();
        let mut by_underlying: BTreeMap<i64, (i64, i64)> = BTreeMap::new();
        let mut alone = Vec::new();
        for (h, p) in held.iter().zip(&positions) {
            let contract = &self.contracts[h.contract];
            let own = p.money.map_or(0, |m| m.exposure) * if contract.kind == "option" { 2 } else { 1 } / 7;
            alone.push(ContractMargin { contract: contract.id, margin: Some(own) });
            let sum = by_underlying.entry(contract.underlying).or_default();
            sum.0 += own * 8 / 10;
            sum.1 += own * 2 / 10;
        }
        let total: i64 = by_underlying.values().map(|(margin, _)| margin).sum();
        let ledger = 15 * LAKH + i64::try_from(number % 40).unwrap() * 5 * LAKH / 2;
        let share = share_of(total, ledger);
        let delivery = if number.is_multiple_of(9) { total / 6 } else { 0 };
        let parts = Parts { total, span: total * 3 / 4, exposure: total / 4, delivery, ..Parts::default() };
        let peak = Peak { margin: total * 11 / 10, at: Timestamp::now().as_millisecond() - 3_600_000, complete: true };
        let is_gap = number % 50 == 13;
        let margin = Margin {
            complete: !is_gap,
            missing: if is_gap { vec!["No margin file for one segment".into()] } else { Vec::new() },
            total: Some(parts),
            tomorrow: total * 9 / 10,
            peak: Some(peak),
            segments: vec![SegmentMargin { segment: "NSEFO".into(), parts: Some(parts), peak: Some(peak) }],
            underlyings: by_underlying
                .into_iter()
                .map(|(underlying, (margin, saved))| UnderlyingMargin {
                    segment: "NSEFO".into(),
                    underlying,
                    margin,
                    saved: Some(saved),
                })
                .collect(),
            alone,
        };
        let limit = Usage {
            limited: "margin_used".into(),
            about: String::new(),
            figure: Some(share),
            limit: 90.0,
            share: Some(share / 0.9),
            severity: if share > 90.0 {
                "breach"
            } else if share > 72.0 {
                "warning"
            } else {
                ""
            }
            .into(),
        };
        Client {
            code: format!("C{:04}", number + 1),
            positions,
            gone: Vec::new(),
            state: Some(State {
                name: format!("Client number {}", number + 1),
                broker_account: if number.is_multiple_of(5) { ACCOUNTS[number % 3].into() } else { String::new() },
                pending: false,
                complete: true,
                booked: 0,
                funds: Some(Funds { ledger, ad_hoc: 0 }),
                margin: Some(margin),
                limits: vec![limit],
            }),
        }
    }
}

#[allow(clippy::cast_precision_loss)]
fn share_of(part: i64, whole: i64) -> f64 {
    (part as f64 / whole as f64 * 1000.0).round() / 10.0
}

fn new_position(dice: &mut Dice, contracts: &[Contract], count: usize) -> Held {
    let contract = usize::try_from(dice.below(i64::try_from(count).unwrap())).unwrap();
    let Contract { lot_size, previous, .. } = &contracts[contract];
    let previous = previous.unwrap_or_default();
    Held {
        contract,
        carried: lot_size * dice.between(-6, 6),
        bought: lot_size * dice.between(0, 3),
        sold: lot_size * dice.between(0, 3),
        average: previous + previous / 100 * dice.between(-3, 3),
    }
}

/// The price of a contract and, in hundredths, its delta.
fn worth(contract: &Contract, prices: &[i64]) -> (i64, i64) {
    let price = prices[usize::try_from(contract.underlying - 1).unwrap()];
    let time_value = price / 60;
    match contract.side.as_str() {
        "CE" => ((price - contract.strike).max(0) + time_value, if price > contract.strike { 70 } else { 30 }),
        "PE" => ((contract.strike - price).max(0) + time_value, if price > contract.strike { -30 } else { -70 }),
        _ => (price, 100),
    }
}

#[allow(clippy::cast_precision_loss)]
fn position(held: &Held, contract: &Contract, prices: &[i64]) -> Position {
    let (price, delta) = worth(contract, prices);
    let previous = contract.previous.unwrap_or(price);
    let net = held.carried + held.bought - held.sold;
    let trades = (held.bought - held.sold) * (price - held.average);
    let day = held.carried * (price - previous) + trades;
    let units = net as f64;
    let is_option = contract.kind == "option";
    Position {
        contract: contract.id,
        carried: held.carried,
        bought: held.bought,
        sold: held.sold,
        average: (net != 0).then_some(held.average),
        in_doubt: false,
        money: Some(Money {
            day_mtm: day / PRICE_PARTS,
            trades_mtm: trades / PRICE_PARTS,
            month_mtm: (held.carried * (price - held.average) + trades) / PRICE_PARTS,
            bought: held.bought * held.average / PRICE_PARTS,
            sold: held.sold * held.average / PRICE_PARTS,
            cost: net * held.average / PRICE_PARTS,
            value: net * price / PRICE_PARTS,
            exposure: (net * price / PRICE_PARTS).abs(),
        }),
        greeks: Some(Greeks {
            delta: units * delta as f64 / 100.0,
            gamma: if is_option { units * 0.0004 } else { 0.0 },
            theta: if is_option { units * -2.5 } else { 0.0 },
            vega: if is_option { units * 4.0 } else { 0.0 },
        }),
    }
}

/// They come and go with the prices.
fn alerts(clients: &[Client], now: Timestamp) -> Vec<Alert> {
    let limits = clients.iter().zip(1..).filter_map(|(c, number)| Some((number, c, c.state.as_ref()?.limits.first()?)));
    limits
        .filter(|(_, _, usage)| !usage.severity.is_empty())
        .map(|(number, client, usage)| Alert {
            number,
            who: client.code.clone(),
            severity: usage.severity.clone(),
            reason: usage.limited.clone(),
            about: String::new(),
            message: format!("Margin used is {} % of the funds, the limit is 90 %", usage.figure.unwrap_or_default()),
            raised_at: now.as_millisecond(),
            breached_at: (usage.severity == "breach").then(|| now.as_millisecond()),
        })
        .collect()
}

/// One of them is old, as on a morning before every exchange has sent its own.
fn margin_files() -> MarginFiles {
    let file =
        |(segment, name, old): (&str, &str, bool)| MarginFile { segment: segment.into(), name: name.into(), old };
    let files = [("NSEFO", "first of the day", false), ("BSEFO", "last of the day before", true), ("MCX", "", false)];
    MarginFiles { all: files.into_iter().map(file).collect() }
}

/// Answers for the desk of the browser that connected last.
#[derive(Clone)]
struct Answers(SharedDesk);

impl Answers {
    fn ask<T>(&self, question: impl FnOnce(&Desk) -> Result<T, String>) -> Result<T, String> {
        let desk = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        question(desk.as_ref().ok_or("there are no margins yet")?)
    }
}

/// Paise as rupees.
fn rupees(paise: i64) -> String {
    format!("{}.{:02}", paise / 100, paise.abs() % 100)
}

impl MarginSource for Answers {
    fn explain(&self, code: &str) -> Result<String, String> {
        if ACCOUNTS.contains(&code) {
            return Ok(format!("{code}: exchange margin {}\n", rupees(ACCOUNT_MARGIN)));
        }
        self.ask(|desk| {
            let number = desk.number_of(code).ok_or_else(|| format!("nobody with positions has the code {code}"))?;
            let state = desk.client(number, &desk.clients[number]).state.unwrap_or_default();
            let margin = state.margin.unwrap_or_default();
            let parts = margin.total.unwrap_or_default();
            let mut lines = vec![
                format!("{code}: margin {}", rupees(parts.total)),
                format!("  SPAN {}, exposure {}", rupees(parts.span), rupees(parts.exposure)),
            ];
            for of in &margin.underlyings {
                let symbol = SYMBOLS[usize::try_from(of.underlying - 1).unwrap()].0;
                lines.push(format!("  NSEFO {symbol}: {}", rupees(of.margin)));
            }
            Ok(lines.join("\n"))
        })
    }

    fn deliveries(&self) -> Result<Vec<Delivery>, String> {
        self.ask(|desk| Ok((0..desk.clients.len()).flat_map(|number| desk.deliveries(number)).collect()))
    }

    fn lot_margins(&self, contracts: &[i64]) -> Result<Vec<LotMargin>, String> {
        self.ask(|desk| {
            let known = desk.contracts.iter().filter(|c| contracts.contains(&c.id));
            Ok(known.map(|contract| desk.lot_margin(contract)).collect())
        })
    }
}

impl PriceSource for Answers {
    fn find(&self, _: &FindQuotesRequest) -> Result<FindQuotesResponse, String> {
        Err("made up figures have no list of contracts".into())
    }

    fn list(&self, contracts: &[i64]) -> Result<Vec<ListedQuote>, String> {
        self.ask(|desk| {
            let known = desk.contracts.iter().filter(|c| contracts.contains(&c.id));
            Ok(known.map(|contract| desk.quote(contract)).collect())
        })
    }
}

impl Desk {
    /// What the contracts would gain. A few options have no volatility.
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
    fn gains(&self, request: &FindGainsRequest) -> FindGainsResponse {
        let of_one = |contract: &Contract| {
            let (symbol, _) = SYMBOLS[usize::try_from(contract.underlying - 1).unwrap()];
            let now = worth(contract, &self.prices).0;
            let gain = |shock: Shock| {
                let moved = self.prices.iter().map(|price| price + (*price as f64 * shock.price).round() as i64);
                let more_volatile = if contract.kind == "option" { now as f64 / 10.0 * shock.volatility } else { 0.0 };
                ((worth(contract, &moved.collect::<Vec<_>>()).0 - now) as f64 + more_volatile) / 10_000.0
            };
            let shock_of = |s: &rpc::scenarios::Scenario| s.own.get(symbol).copied().or(s.usual).unwrap_or_default();
            let is_known = contract.kind != "option" || contract.id % 31 != 0;
            let gains = request.scenarios.iter().map(|s| gain(shock_of(s))).collect();
            ContractGains { contract: contract.id, is_known, gains: if is_known { gains } else { Vec::new() } }
        };
        let day = kernel::ist::now().date().to_string();
        FindGainsResponse { day, all: self.contracts.iter().map(of_one).collect() }
    }
}

impl Desk {
    #[allow(clippy::cast_precision_loss)]
    fn quote(&self, contract: &Contract) -> ListedQuote {
        let paise = |price: i64| rupees(price / PRICE_PARTS);
        let (price, delta) = worth(contract, &self.prices);
        let traded_today = contract.id % 9 != 0;
        let greeks = (contract.kind == "option").then(|| prices::Greeks {
            volatility: 0.145,
            volatility_from: "last trade".into(),
            underlying_traded_today: true,
            delta: delta as f64 / 100.0,
            gamma: 0.0004,
            theta: -2.5,
            vega: 4.0,
            theoretical: paise(price),
        });
        ListedQuote {
            contract: contract.id,
            quote: Some(Quote { last: Some(paise(price)), traded_today, greeks, ..Quote::default() }),
            previous: contract.previous.map(paise),
            traded_at: Some(Timestamp::now().as_millisecond() - if traded_today { 0 } else { 100_000_000 }),
            underlying: self.prices.get(usize::try_from(contract.underlying - 1).unwrap()).copied().map(paise),
        }
    }

    fn number_of(&self, code: &str) -> Option<usize> {
        let number: usize = code.strip_prefix('C')?.parse().ok()?;
        number.checked_sub(1).filter(|at| *at < self.clients.len())
    }

    /// For the clients that `client` gives a delivery margin.
    #[allow(clippy::cast_possible_truncation)]
    fn deliveries(&self, number: usize) -> Vec<Delivery> {
        if !number.is_multiple_of(9) {
            return Vec::new();
        }
        let shares = SYMBOLS.iter().enumerate().skip(2);
        shares
            .filter_map(|(at, (symbol, _))| {
                let count = self.in_futures(&self.clients[number], at).1 as i64;
                let price = self.prices[at] / PRICE_PARTS;
                let has_price = at != 5;
                (count != 0).then(|| Delivery {
                    client: format!("C{:04}", number + 1),
                    segment: "NSEFO".into(),
                    underlying: (*symbol).into(),
                    expiry: self.contracts[0].expiry.clone(),
                    trading_days_left: 3,
                    shares: Some(count.to_string()),
                    charged: Some(count.abs().to_string()),
                    price: has_price.then(|| rupees(price)),
                    rate: Some("22.5".into()),
                    step: "20".into(),
                    margin: has_price.then(|| rupees(count.abs() * price * 225 / 1000 / 5)),
                })
            })
            .collect()
    }

    fn lot_margin(&self, contract: &Contract) -> LotMargin {
        let price = self.prices[usize::try_from(contract.underlying - 1).unwrap()] / PRICE_PARTS;
        let value = price * contract.lot_size;
        let side = |span: i64, exposure: i64| LotSide {
            total: rupees(span + exposure),
            span: rupees(span),
            exposure: rupees(exposure),
            additional: "0".into(),
            tender: "0".into(),
            cash: "0".into(),
            delivery: "0".into(),
            missing: String::new(),
        };
        let (bought, sold) = match contract.kind.as_str() {
            "future" => (side(value / 8, value / 50), side(value / 8, value / 50)),
            "option" => (side(0, 0), side(value / 9, value / 50)),
            _ => {
                let missing = || LotSide { missing: "the rate of the share is missing".into(), ..LotSide::default() };
                (missing(), missing())
            }
        };
        LotMargin { contract: contract.id, value: Some(rupees(value)), bought: Some(bought), sold: Some(sold) }
    }
}

type SharedDesk = Arc<Mutex<Option<Desk>>>;

async fn tell(updates: Sender<Update>, clients: i64, positions: i64, shared: SharedDesk) {
    let mut desk = Desk::new(clients, positions);
    let mut is_first = true;
    while updates.send(desk.picture(is_first)).await.is_ok() {
        is_first = false;
        *shared.lock().unwrap_or_else(PoisonError::into_inner) = Some(desk.clone());
        tokio::time::sleep(Duration::from_secs(1)).await;
        desk.move_prices();
    }
}

#[tokio::main]
async fn main() {
    let mut words = std::env::args().skip(1);
    let socket = words.next().expect("the first word is the path of the socket");
    let clients = words.next().map_or(200, |w| w.parse().expect("how many clients"));
    let positions = words.next().map_or(25, |w| w.parse().expect("how many positions each has"));
    let started_at = Timestamp::now();
    let status = Arc::new(move || NodeStatus {
        role: "core".into(),
        version: "made-up figures".into(),
        started_at,
        checks: vec![Check {
            name: "figures".into(),
            state: Condition::Warning,
            detail: "all of them are made up".into(),
        }],
    });
    let shared = SharedDesk::default();
    let answers = Answers(Arc::clone(&shared));
    let asked = answers.clone();
    let gains = Arc::new(move |request: &FindGainsRequest| asked.ask(|desk| Ok(desk.gains(request))));
    let live = Arc::new(move |updates| {
        tokio::spawn(tell(updates, clients, positions, Arc::clone(&shared)));
    });
    let incoming = rpc::listen(socket.as_ref()).expect("the socket can be opened");
    tonic::transport::Server::builder()
        .add_service(rpc::node_server(status))
        .add_service(rpc::live::server(live))
        .add_service(rpc::margins::server(answers.clone()))
        .add_service(rpc::prices::server(answers))
        .add_service(rpc::scenarios::server(gains))
        .serve_with_incoming(incoming)
        .await
        .expect("the server runs");
}
