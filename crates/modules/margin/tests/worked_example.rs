//! A margin from small files in the exchanges' formats, compared with figures worked out by hand.

use std::collections::HashMap;

use jiff::civil::date;
use kernel::Segment;
use margin::{Basis, CashRates, FileInUse, On, Prices, Rates, margin, rate_files, share_rates, span_file};
use reference::{Contract, DayState, Identity, SegmentDay, Side, Snapshot, Terms, Underlying, UnderlyingKind};
use rust_decimal::{Decimal, dec};

const SHARE: i64 = 1;
const JAN: i64 = 2;
const FEB: i64 = 3;
const CALL: i64 = 4;

/// The share trades at 1050. A future loses 80 in scenario 13, the call with strike 1000 loses 40.
fn span() -> Vec<u8> {
    let losses = |most: i32| {
        let of = |n: usize| if n == 12 { most } else { -most * i32::from(n == 10) };
        (0..16).map(|n| format!("<a>{}</a>", of(n))).collect::<String>()
    };
    let future = |id: i64, expiry: &str, price: &str| {
        let losses = losses(80);
        format!("<fut><cId>{id}</cId><pe>{expiry}</pe><p>{price}</p><cvf>1</cvf><ra>{losses}<d>1</d></ra></fut>")
    };
    let leg = |expiry: &str, side: &str| format!("<pLeg><pe>{expiry}</pe><rs>{side}</rs><i>1</i></pLeg>");
    let link = |kind: &str| format!("<pfLink><pfCode>ALPHA</pfCode><pfType>{kind}</pfType></pfLink>");
    format!(
        "<spanFile><date>20270104</date>\
         <phyPf><pfId>9</pfId><phy><cId>9</cId><p>1050</p></phy></phyPf>\
         <futPf><pfId>1</pfId><pfCode>ALPHA</pfCode>{}{}</futPf>\
         <oopPf><pfId>2</pfId><pfCode>ALPHA</pfCode><series><pe>20270128</pe><cvf>1</cvf>\
         <undC><pfId>9</pfId><cId>9</cId></undC>\
         <opt><o>C</o><k>1000</k><p>55</p><ra>{}<d>0.6</d></ra></opt></series></oopPf>\
         <ccDef><cc>ALPHA</cc>{}{}<dSpread><rate><val>17.5</val></rate>{}{}</dSpread></ccDef></spanFile>",
        future(1, "20270128", "1052"),
        future(2, "20270225", "1060"),
        losses(40),
        link("FUT"),
        link("OOP"),
        leg("20270128", "A"),
        leg("20270225", "B"),
    )
    .into_bytes()
}

fn day() -> Snapshot {
    let contract = |id, identity| Contract {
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
        underlying_id: 1,
        closing: None,
    };
    let (jan, feb, symbol) = (date(2027, 1, 28), date(2027, 2, 25), || "ALPHA".to_string());
    let shares = vec![contract(SHARE, Identity::Cash { symbol: symbol(), series: Some("EQ".into()) })];
    let derivatives = vec![
        contract(JAN, Identity::Future { symbol: symbol(), expiry: jan }),
        contract(FEB, Identity::Future { symbol: symbol(), expiry: feb }),
        contract(CALL, Identity::Option { symbol: symbol(), expiry: jan, strike: dec!(1000), side: Side::Call }),
    ];
    let of = |segment, contracts| (segment, SegmentDay::new(date(2027, 1, 4), DayState::Ready, contracts));
    let isin = Some("INE000A01010".to_string());
    Snapshot {
        days: HashMap::from([of(Segment::NseCash, shares), of(Segment::NseFo, derivatives)]),
        underlyings: HashMap::from([(1, Underlying { kind: UnderlyingKind::Share, symbol: symbol(), isin })]),
        ..Snapshot::default()
    }
}

fn rates() -> Rates {
    let list = "Sr No.,Symbol,Instrument Type,Normal,Additional,Total applicable ELM%\n1,ALPHA,OTH,3.5,0,3.5\n";
    let list = rate_files::share_exposure(list.as_bytes()).unwrap().good;
    let cash = "10,04012027,0.00,0000001\n20,ALPHA,EQ,INE000A01010,6.51,0.00,12.50,3.50,0.00,16.00\n";
    Rates {
        shares: share_rates(list.into_iter().map(|l| (l.symbol, l.is_for_far_options, l.percent))),
        cash: CashRates::new(rate_files::cash(cash.as_bytes()).unwrap().1.good),
        ..Rates::default()
    }
}

struct At1050;

impl Prices for At1050 {
    fn of_contract(&self, _: i64) -> Option<Decimal> {
        Some(dec!(1050))
    }

    fn of_underlying(&self, _: i64) -> Option<Decimal> {
        Some(dec!(1050))
    }
}

#[test]
fn a2_a_calendar_spread_with_a_bought_call_and_shares() {
    let file = FileInUse {
        name: "nsccl.20270104.i01.spn".into(),
        hash: "made up".into(),
        is_old: false,
        is_after_close: false,
    };
    let files = HashMap::from([(Segment::NseFo, (file, span_file::read(&span()).unwrap().file))]);
    let basis = Basis::new(&day(), files, &rates());
    let out = margin(&basis, On::Today, [(SHARE, 100), (JAN, -650), (FEB, 650), (CALL, 650)], &At1050);
    assert_eq!(out.missing, []);
    let [cash, derivatives] = &out.segments[..] else { panic!("two segments") };

    // 100 x 1050 x 16 %
    assert_eq!(cash.parts().cash, dec!(16800));

    let [alpha] = &derivatives.underlyings[..] else { panic!("one underlying") };
    let [span] = &alpha.spans[..] else { panic!("nothing expires today") };
    // the futures cancel each other out in every scenario: 650 x 40
    assert_eq!((span.scan_risk, span.worst_scenario), (dec!(26000), Some(13)));
    // January: -650 + 650 x 0.6 = -260 against 650 in February: 260 x 17.50
    assert_eq!(span.month_spread_charge, dec!(4550));
    // 650 x 55
    assert_eq!(span.net_option_value, dec!(35750));
    // 26000 + 4550 - 35750
    assert_eq!(span.margin, dec!(-5200));
    // a third of 650 x 1060 x 3.5 %, which is 8038.33
    assert_eq!(alpha.parts.exposure, dec!(8038));

    // a SPAN margin below zero lowers nothing else
    assert_eq!(derivatives.parts().total(), dec!(8038));
    assert_eq!(out.total(), dec!(24838));
}
