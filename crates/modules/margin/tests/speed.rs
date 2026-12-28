//! How long the margins of many clients take. For the real figure:
//! `cargo test --release -p margin --test speed -- --nocapture`

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

use jiff::Timestamp;
use jiff::civil::date;
use kernel::Segment;
use margin::{Basis, CashRates, ClientPositions, FileInUse, Live, Peaks, Prices, Rates, rate_files, span_file};
use reference::{Contract, DayState, Identity, SegmentDay, Side, Snapshot, Terms, Underlying, UnderlyingKind};
use rust_decimal::{Decimal, dec};

const SHARES: i64 = 200;
const STRIKES: i64 = 40;
const CLIENTS: usize = 500;
/// Of each client, one in four a share.
const POSITIONS: i64 = 100;

struct At(Decimal);

impl Prices for At {
    fn of_contract(&self, _: i64) -> Option<Decimal> {
        Some(self.0)
    }

    fn of_underlying(&self, _: i64) -> Option<Decimal> {
        Some(self.0)
    }
}

fn day() -> (Snapshot, String, String) {
    let (day, expiry) = (date(2027, 1, 4), date(2027, 1, 28));
    let (mut shares, mut options, mut underlyings) = (Vec::new(), Vec::new(), HashMap::new());
    let (mut span, mut cash) = ("<spanFile><date>20270104</date>".to_string(), format!("10,04012027,0.00,{SHARES}\n"));
    let losses: String = (0..16).map(|n| format!("<a>{}</a>", n * 7 - 50)).collect();
    let mut id = 0;
    let mut contract = |identity, underlying_id| {
        id += 1;
        let terms = Terms {
            token: id,
            name: None,
            lot_size: 1,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        };
        Contract { id, identity, terms, underlying_id, closing: None }
    };
    for n in 1..=SHARES {
        let (symbol, isin) = (format!("S{n}"), format!("INE{n:06}01011"));
        shares.push(contract(Identity::Cash { symbol: symbol.clone(), series: Some("EQ".into()) }, n));
        cash += &format!("20,{symbol},EQ,{isin},6.51,0.00,12.50,3.50,0.00,16.00\n");
        span += &format!("<phyPf><pfId>9{n}</pfId><phy><cId>9</cId><p>1050</p></phy></phyPf>");
        span += &format!(
            "<oopPf><pfId>{n}</pfId><pfCode>{symbol}</pfCode><series><pe>20270128</pe><cvf>1</cvf>\
             <undC><pfId>9{n}</pfId><cId>9</cId></undC>"
        );
        for strike in (1..=STRIKES).map(|s| Decimal::from(s * 50)) {
            for (side, letter) in [(Side::Call, "C"), (Side::Put, "P")] {
                options.push(contract(Identity::Option { symbol: symbol.clone(), expiry, strike, side }, n));
                span += &format!("<opt><o>{letter}</o><k>{strike}</k><p>55</p><ra>{losses}<d>0.5</d></ra></opt>");
            }
        }
        span += "</series></oopPf>";
        let link = format!("<pfLink><pfCode>{symbol}</pfCode><pfType>OOP</pfType></pfLink>");
        span += &format!("<ccDef><cc>{symbol}</cc>{link}</ccDef>");
        underlyings.insert(n, Underlying { kind: UnderlyingKind::Share, symbol, isin: Some(isin) });
    }
    let days = [(Segment::NseCash, shares), (Segment::NseFo, options)];
    let days = days.map(|(segment, contracts)| (segment, SegmentDay::new(day, DayState::Ready, contracts)));
    (Snapshot { days: days.into(), underlyings, ..Snapshot::default() }, span + "</spanFile>", cash)
}

#[test]
fn a5_all_margins_of_50_000_positions_are_new_within_half_a_second() {
    let (snapshot, span, cash) = day();
    let file = FileInUse { name: "made up".into(), hash: "made up".into(), is_old: false, is_after_close: false };
    let files = || HashMap::from([(Segment::NseFo, (file.clone(), span_file::read(span.as_bytes()).unwrap().file))]);
    let rates = Rates { cash: CashRates::new(rate_files::cash(cash.as_bytes()).unwrap().1.good), ..Rates::default() };
    let basis = || Arc::new(Basis::new(&snapshot, files(), &rates));
    let ids = |segment: Segment| snapshot.days[&segment].contracts().iter().map(|c| c.id).collect::<Vec<_>>();
    let (shares, options) = (ids(Segment::NseCash), ids(Segment::NseFo));

    let mut live = Live::new(basis(), basis(), Timestamp::UNIX_EPOCH, Peaks::default());
    for client in 0..CLIENTS {
        let mut held: Vec<(i64, i64)> = (0..POSITIONS)
            .map(|n| {
                let at = client * 31 + usize::try_from(n).unwrap() * 17;
                let of = if n % 4 == 0 { &shares } else { &options };
                (of[at % of.len()], if n % 3 == 0 { -50 } else { 50 })
            })
            .collect();
        held.sort_unstable();
        held.dedup_by_key(|p| p.0);
        live.set(ClientPositions {
            client: format!("C{client}").into(),
            account: Some(format!("A{}", client % 20).into()),
            restated: 0,
            is_complete: true,
            carried: held.clone(),
            held,
        });
    }
    for (what, price) in [("everything", dec!(1000)), ("no change", dec!(1000)), ("every share's price", dec!(1001))] {
        let started = Instant::now();
        let clients = live.calculate(&At(price), &At(dec!(1000)), Timestamp::UNIX_EPOCH, true);
        let took = started.elapsed();
        println!("{what}: {clients} clients in {took:?}");
        // a build for tests is many times slower
        assert!(cfg!(debug_assertions) || took < Duration::from_millis(500), "{took:?}");
    }
}
