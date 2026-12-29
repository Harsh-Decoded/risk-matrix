use std::time::{Duration, Instant};

use ::limits::{
    BanHolder, BanStanding, BannedBy, BannedStock, Cost, IndexPosition, IndexSide, IndexUsage, Judgement, Limited,
    Severity, Usage,
};
use jiff::civil::date;
use margin::{AccountMargin, Bases, Basis, FileInUse, Gap, Peak};
use market_data::Quote;
use positions::{Opening, OpeningLine};
use reference::{
    Client as Listed, ClientFunds, ClientStatus, ClosingPrices, Contract, DayState, Identity, SegmentDay,
    Side as Right, Terms, Underlying as OfDay, UnderlyingKind,
};
use rust_decimal::dec;
use trades::{Gaps, Side, Standing as Counting, TradeChange};

use super::*;

const TODAY: Date = date(2026, 12, 29);
const AT: Timestamp = Timestamp::UNIX_EPOCH;

/// Calls on XYZ with one strike for each number up to `contracts`, which ended at 200 the day before.
fn day(clients: &[&str], contracts: i64) -> Arc<Snapshot> {
    let contract = |id: i64| Contract {
        id,
        identity: Identity::Option {
            symbol: "XYZ".into(),
            expiry: date(2027, 1, 25),
            strike: Decimal::from(id * 100),
            side: Right::Call,
        },
        terms: Terms {
            token: id,
            name: None,
            lot_size: 10,
            multiplier: Decimal::ONE,
            tick_size: None,
            units: Decimal::ONE,
            asset_code: None,
        },
        underlying_id: 7,
        closing: Some(ClosingPrices { settlement: Some(dec!(200)), ..ClosingPrices::default() }),
    };
    let client = |code: &&str| Listed {
        code: (*code).into(),
        name: format!("Name of {code}"),
        status: ClientStatus::Open,
        pan: None,
        broker_account: Some("A1".into()),
        trade_ids: vec![],
    };
    let contracts = (1..=contracts).map(contract).collect();
    Arc::new(Snapshot {
        days: [(Segment::NseFo, SegmentDay::new(TODAY, DayState::Ready, contracts))].into(),
        underlyings: [(7, OfDay { kind: UnderlyingKind::Share, symbol: "XYZ".into(), isin: None })].into(),
        clients: clients.iter().map(client).collect(),
        ..Snapshot::default()
    })
}

/// Each client brought 10 of contract 1 into the day at 190.
fn live(day: &Arc<Snapshot>, holders: &[&str]) -> Live {
    let line = |code: &&str| OpeningLine { client: (*code).into(), contract: 1, quantity: 10, cost: dec!(1900) };
    let lines = holders.iter().map(line).collect();
    let opening = Opening { day: TODAY, lines, booked: vec![], unrecognised: vec![] };
    Live::new(Arc::clone(day), &opening, &[], &Gaps::default(), None)
}

fn trade(client: &str, contract: i64, standing: Counting) -> TradeChange {
    TradeChange {
        number: 1,
        id: 1,
        day: TODAY,
        contract,
        trade_id: client.into(),
        side: Side::Buy,
        quantity: 5,
        price: dec!(100),
        standing,
    }
}

fn prices(day: &Arc<Snapshot>, last: Decimal) -> Market {
    Market::made_up(Arc::clone(day), [(1, Quote { last: Some(last), traded_today: true, ..Quote::default() })])
}

fn only<'a>(live: &'a Live, funds: &'a Funds) -> Picture<'a> {
    Picture { live, market: None, margins: None, standing: None, funds }
}

fn codes(update: &Update) -> Vec<&str> {
    update.clients.iter().map(|c| &*c.code).collect()
}

#[test]
fn p2_a_reader_gets_everything_once_and_then_only_what_changed() {
    let day = day(&["C1", "C2", "IDLE"], 2);
    let (mut live, funds, mut teller) = (live(&day, &["C1", "C2"]), Funds::default(), Teller::default());

    let first = teller.next(&only(&live, &funds), AT);
    assert!(first.is_new && first.update.whole);
    assert_eq!(first.update.day, "2026-12-29");
    assert_eq!(codes(&first.update), ["C1", "C2"], "a client without anything is not worth a line");
    let state = first.update.clients[0].state.as_ref().unwrap();
    assert_eq!(
        (&*state.name, &*state.broker_account, state.pending, state.complete),
        ("Name of C1", "A1", false, true)
    );
    let contract = &first.update.contracts[..];
    assert_eq!((contract.len(), contract[0].strike, &*contract[0].side), (1, 1_000_000, "CE"));
    assert_eq!((first.update.underlyings.len(), &*first.update.underlyings[0].symbol), (1, "XYZ"));

    let second = teller.next(&only(&live, &funds), AT);
    assert!(!second.is_new && !second.update.whole && second.update.clients.is_empty());

    live.apply(&[trade("C2", 2, Counting::Counts)], &Gaps::default());
    let third = teller.next(&only(&live, &funds), AT).update;
    assert_eq!((codes(&third), third.contracts.len(), third.contracts[0].id), (vec!["C2"], 1, 2));
    assert_eq!(third.clients[0].positions.iter().map(|p| p.contract).collect::<Vec<_>>(), [2], "not the other one");
    assert!(third.clients[0].state.is_none());
}

#[test]
fn a_new_price_changes_the_mark_once_and_the_money_of_everybody_who_holds_it() {
    let day = day(&["C1", "C2"], 1);
    let (mut live, funds, mut teller) = (live(&day, &["C1", "C2"]), Funds::default(), Teller::default());
    let _ = teller.next(&only(&live, &funds), AT);
    live.revalue(&prices(&day, dec!(210.05)));
    let update = teller.next(&only(&live, &funds), AT).update;
    assert_eq!(
        (update.marks.len(), update.marks[0].price, &*update.marks[0].price_from),
        (1, Some(2_100_500), "last trade")
    );
    assert_eq!(codes(&update), ["C1", "C2"]);
    // 10 at 210.05 less 10 at 200, in paise
    assert_eq!(update.clients[0].positions[0].money.unwrap().day_mtm, 10_050);
}

#[test]
fn a_position_that_is_taken_back_is_gone() {
    let day = day(&["C1"], 2);
    let (mut live, funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    live.apply(&[trade("C1", 2, Counting::Counts)], &Gaps::default());
    assert_eq!(teller.next(&only(&live, &funds), AT).update.clients[0].positions.len(), 2);
    live.apply(&[trade("C1", 2, Counting::Replaced)], &Gaps::default());
    let update = teller.next(&only(&live, &funds), AT).update;
    assert_eq!((update.clients[0].positions.len(), &update.clients[0].gone[..]), (0, &[2][..]));
}

#[test]
fn a_client_with_funds_and_no_position_is_told_and_an_unknown_code_is_pending() {
    let day = day(&["C1", "IDLE"], 1);
    let (mut live, mut funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    funds.by_client.insert("IDLE".into(), ClientFunds { ledger: dec!(-10.5), ad_hoc: dec!(3) });
    live.apply(&[trade("T9", 1, Counting::Counts)], &Gaps::default());
    let update = teller.next(&only(&live, &funds), AT).update;
    assert_eq!(codes(&update), ["C1", "IDLE", "T9"]);
    let state = |at: usize| update.clients[at].state.as_ref().unwrap();
    let funds = state(1).funds.unwrap();
    assert_eq!((funds.ledger, funds.ad_hoc), (-1050, 300));
    assert_eq!((state(1).pending, state(2).pending, &*state(2).name), (false, true, ""));
}

#[test]
fn nobody_with_positions_is_said_once_and_the_next_day_is_whole_again() {
    let (mut teller, funds) = (Teller::default(), Funds::default());
    let nothing = teller.nothing(AT);
    assert!(nothing.is_new && nothing.update.whole && nothing.update.day.is_empty());
    assert!(!teller.nothing(AT).is_new);
    let day = day(&["C1"], 1);
    let live = live(&day, &["C1"]);
    assert!(teller.next(&only(&live, &funds), AT).update.whole);
    let gone = teller.nothing(AT);
    assert!(gone.is_new && gone.update.whole);
}

#[test]
fn a_source_that_cannot_be_read_is_news() {
    let day = day(&["C1"], 1);
    let (mut live, funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    let _ = teller.next(&only(&live, &funds), AT);
    live.apply(&[], &Gaps { sources: vec!["One".into()], ..Gaps::default() });
    let news = teller.next(&only(&live, &funds), AT);
    assert!(news.is_new);
    assert_eq!(news.update.missing_sources, ["One"]);
}

fn margins(day: &Arc<Snapshot>, alone: [(i64, Option<Decimal>); 2], missing: Vec<Missing>) -> Margins {
    let parts = margin::Parts { span: dec!(1000), exposure: dec!(200), ..margin::Parts::default() };
    let of_xyz = margin::UnderlyingMargin { underlying: 7, spans: vec![], parts };
    let segments = vec![margin::SegmentMargin { segment: Segment::NseFo, underlyings: vec![of_xyz] }];
    let now = margin::Margin { segments, missing };
    let of = ClientMargin { now, alone: alone.into(), has_all_positions: true, ..ClientMargin::default() };
    let peak = Peak { margin: dec!(1500), at: AT, is_complete: true, file: None, file_hash: None };
    let account = AccountMargin { of_clients: dec!(1700), has_all_positions: true, ..AccountMargin::default() };
    Margins {
        day: Arc::clone(day),
        bases: Arc::default(),
        at: AT,
        missing_sources: vec![],
        clients: [("C1".into(), Arc::new(of))].into(),
        accounts: [("A1".into(), Arc::new(account))].into(),
        peaks: [("C1".into(), vec![(PeakOf::Everything, peak)])].into(),
    }
}

#[test]
fn a_margin_says_what_the_positions_save_each_other_and_only_when_that_is_known() {
    let day = day(&["C1"], 2);
    let (mut live, funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    live.apply(&[trade("C1", 2, Counting::Counts)], &Gaps::default());
    let known = margins(&day, [(1, Some(dec!(900))), (2, Some(dec!(700)))], vec![]);
    let update = teller.next(&Picture { margins: Some(&known), ..only(&live, &funds) }, AT).update;
    let margin = update.clients[0].state.as_ref().unwrap().margin.as_ref().unwrap();
    assert!(margin.complete && margin.missing.is_empty());
    assert_eq!((margin.total.unwrap().total, margin.peak.unwrap().margin), (120_000, 150_000));
    assert_eq!((margin.underlyings[0].margin, margin.underlyings[0].saved), (120_000, Some(40_000)));
    let accounts = update.accounts.unwrap();
    assert_eq!((&*accounts.all[0].code, accounts.all[0].saved_by_netting), ("A1", 170_000));

    let gap = Missing { contract: 2, what: Gap::Risk };
    let unknown = margins(&day, [(1, Some(dec!(900))), (2, None)], vec![gap]);
    let update = teller.next(&Picture { margins: Some(&unknown), ..only(&live, &funds) }, AT).update;
    let margin = update.clients[0].state.as_ref().unwrap().margin.as_ref().unwrap();
    assert_eq!((margin.complete, margin.underlyings[0].saved, margin.alone[1].margin), (false, None, None));
    assert_eq!(margin.missing, ["XYZ 25 Jan 2027 200 call: the SPAN file does not have it"]);
    assert!(update.accounts.is_none(), "they are the same as before");
}

#[test]
fn e1_an_old_margin_file_is_named_and_a_missing_one_too() {
    let day = day(&["C1"], 2);
    let (live, funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    let with = |files: &[(Segment, Option<FileInUse>)]| {
        let mut basis = Basis::default();
        files.iter().for_each(|(segment, file)| basis.segments.entry(*segment).or_default().file.clone_from(file));
        let mut bases = Bases::default();
        bases.newest = Arc::new(basis);
        Margins { bases: Arc::new(bases), ..margins(&day, [(1, None), (2, None)], vec![]) }
    };
    let old = FileInUse { name: "one.spn".into(), hash: "".into(), is_old: true, is_after_close: true };
    let first = with(&[(Segment::Mcx, None), (Segment::NseCash, None), (Segment::NseFo, Some(old.clone()))]);
    let mut files = |margins: &Margins| {
        let update = teller.next(&Picture { margins: Some(margins), ..only(&live, &funds) }, AT).update;
        let line = |f: rpc::live::MarginFile| (f.segment, f.name, f.old);
        update.margin_files.map(|files| files.all.into_iter().map(line).collect::<Vec<_>>())
    };
    let line = |segment: &str, name: &str, is_old| (segment.to_string(), name.to_string(), is_old);
    assert_eq!(files(&first), Some(vec![line("NSEFO", "one.spn", true), line("MCX", "", false)]));
    assert_eq!(files(&first), None, "nothing is new");
    let next = with(&[(Segment::NseFo, Some(FileInUse { is_old: false, ..old }))]);
    assert_eq!(files(&next), Some(vec![line("NSEFO", "one.spn", false)]));
}

#[test]
fn margins_and_limits_of_another_day_are_not_known_yet() {
    let (day, before) = (day(&["C1"], 1), day(&["C1"], 1));
    let (live, funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    let old = margins(&before, [(1, None), (2, None)], vec![]);
    let usage = Usage {
        limited: Limited::Loss,
        about: About::Contract(1),
        figure: Some(dec!(50)),
        limit: dec!(200),
        severity: Some(Severity::Warning),
    };
    let usage = BTreeMap::from([(Arc::from("C1"), Arc::new(vec![usage]))]);
    let mut standing = Standing { day: date(2026, 12, 28), usage, alerts: vec![], bans: None, index_options: vec![] };
    let picture = Picture { margins: Some(&old), standing: Some(&standing), ..only(&live, &funds) };
    let update = teller.next(&picture, AT).update;
    let state = update.clients[0].state.as_ref().unwrap();
    assert!(state.margin.is_none() && state.limits.is_empty() && update.accounts.is_none());

    standing.day = TODAY;
    let update = teller.next(&Picture { standing: Some(&standing), ..only(&live, &funds) }, AT).update;
    let limit = &update.clients[0].state.as_ref().unwrap().limits[0];
    assert_eq!((&*limit.about, limit.share, &*limit.severity), ("XYZ 25 Jan 2027 100 call", Some(25.0), "warning"));
}

#[test]
fn bans_and_index_options_are_told_when_they_change() {
    let day = day(&["C1"], 1);
    let (live, funds, mut teller) = (live(&day, &["C1"]), Funds::default(), Teller::default());
    let update = teller.next(&only(&live, &funds), AT).update;
    assert!(update.bans.is_none() && update.index_options.is_none(), "nobody has looked yet");

    let result = Judgement { base: dec!(-10), now: dec!(12.5), over: dec!(12.5), estimated: 1, unknown: 0 };
    let cost = Some(Cost { value: dec!(1250.50), penalty: None });
    let holders = vec![BanHolder { who: "C1".into(), result, cost }];
    let stock = BannedStock { underlying: 7, symbol: "XYZ".into(), by: BannedBy::Desk, holders };
    let bans = BanStanding { banned: vec![stock], near: vec![("ABC".into(), dec!(91.234))] };
    let usage = IndexUsage {
        side: IndexSide::Net,
        value: dec!(100),
        limit: dec!(80),
        value_at_the_end: dec!(0),
        limit_at_the_end: dec!(50),
        severity: Some(Severity::Breach),
    };
    let position = IndexPosition {
        who: "A1".into(),
        underlying: 8,
        symbol: "INDEX".into(),
        long: dec!(1.005),
        short: dec!(0),
        price: Some(dec!(24000.5)),
        sides: vec![usage],
        is_estimate: false,
    };
    let mut standing = Standing {
        day: TODAY,
        usage: BTreeMap::new(),
        alerts: vec![],
        bans: Some(Arc::new(bans)),
        index_options: vec![position],
    };
    let mut told =
        |standing: &Standing| teller.next(&Picture { standing: Some(standing), ..only(&live, &funds) }, AT).update;
    let update = told(&standing);
    let bans = update.bans.unwrap();
    let holder = &bans.stocks[0].holders[0];
    assert!(bans.known && bans.stocks[0].by_the_desk && holder.changed_side);
    assert_eq!((holder.allowed, holder.now, holder.value, holder.penalty), (-10.0, 12.5, Some(125_050), None));
    assert_eq!((&*bans.near[0].symbol, bans.near[0].share), ("ABC", 91.23));
    let position = &update.index_options.unwrap().all[0];
    let side = &position.sides[0];
    assert_eq!(
        (position.price, &*side.side, side.value, &*side.severity),
        (Some(240_005_000), "net", 10_000, "breach")
    );

    let update = told(&standing);
    assert!(update.bans.is_none() && update.index_options.is_none(), "nothing has changed");
    standing.index_options.clear();
    let update = told(&standing);
    assert!(update.bans.is_none() && update.index_options.is_some_and(|i| i.known && i.all.is_empty()));
}

/// Positions stand still while somebody looks at them. For the real figure: `cargo test --release -p app speed -- --nocapture`
#[test]
fn speed_a_second_of_a_busy_market_takes_a_fraction_of_it() {
    let names: Vec<String> = (0..2_000).map(|n| format!("C{n:04}")).collect();
    let codes: Vec<&str> = names.iter().map(|n| &**n).collect();
    let day = day(&codes, 1_000);
    let lines = codes
        .iter()
        .enumerate()
        .flat_map(|(at, code)| (0..25).map(move |n| (*code, (at as i64 * 7 + n * 13) % 1_000 + 1)));
    let lines =
        lines.map(|(code, contract)| OpeningLine { client: code.into(), contract, quantity: 10, cost: dec!(1900) });
    let opening = Opening { day: TODAY, lines: lines.collect(), booked: vec![], unrecognised: vec![] };
    let mut live = Live::new(Arc::clone(&day), &opening, &[], &Gaps::default(), None);
    let (funds, mut teller) = (Funds::default(), Teller::default());
    let mut look = |live: &Live, what: &str| {
        let start = Instant::now();
        let update = teller.next(&only(live, &funds), AT).update;
        println!("{what}: {} clients in {:?}", update.clients.len(), start.elapsed());
        start.elapsed()
    };
    look(&live, "everything");
    let quote = |last| Quote { last: Some(last), traded_today: true, ..Quote::default() };
    live.revalue(&Market::made_up(Arc::clone(&day), (1..=1_000).map(|id| (id, quote(dec!(210))))));
    let took = look(&live, "every price");
    look(&live, "nothing");
    assert!(took < Duration::from_secs(2), "{took:?}");
}
