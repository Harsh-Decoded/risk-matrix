//! Whole loads from a folder into a real PostgreSQL. `scripts/check.sh` starts one and runs these too.

use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use day_cycle::{LoadError, Outcome, Places, Report, load_day};
use flate2::Compression;
use flate2::write::GzEncoder;
use jiff::civil::{Date, date};
use kernel::Segment::{self, BseCash, Mcx, NseCash, NseCurrency, NseFo};
use positions::{Layout, read_opening};
use reference::{DayState, Snapshot, read_snapshot};
use rust_decimal::{Decimal, dec};
use sqlx::PgPool;

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);

const NO_OPENING: &str = "no settings say how the broker writes the opening positions, so there are none";

/// A folder of made-up files that is gone when the test is over.
struct Files(PathBuf);

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const CLOSING_COLUMNS: &str = "TradDt,Sgmt,Src,FinInstrmId,ISIN,TckrSymb,SctySrs,XpryDt,StrkPric,OptnTp,ClsPric,\
                               PrvsClsgPric,UndrlygPric,SttlmPric,OpnIntrst";

impl Files {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("load-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    fn places<'a>(&'a self, margin_files: &'a Path, opening: Option<&'a Layout>) -> Places<'a> {
        Places { folder: &self.0, margin_files, opening }
    }

    fn list(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }

    fn put(&self, day: Date, name: &str, text: &str) {
        std::fs::create_dir_all(self.0.join(day.to_string())).unwrap();
        std::fs::write(self.0.join(day.to_string()).join(name), text).unwrap();
    }

    fn remove(&self, day: Date, name: &str) {
        std::fs::remove_file(self.0.join(day.to_string()).join(name)).unwrap();
    }

    fn holidays(&self, of_shares: &str) {
        let one = |date: &str| format!(r#"[{{"tradingDate":"{date}","description":"A holiday"}}]"#);
        let (shares, new_year) = (one(of_shares), one("01-Jan-2026"));
        self.list(
            "holidays-2026.json",
            &format!(r#"{{"CM":{shares},"FO":{shares},"CD":{new_year},"COM":{new_year}}}"#),
        );
    }

    /// `options` calls on NIFTY with ever higher strikes, and one future.
    fn nse_fo(&self, day: Date, options: usize, lot: u32) {
        let mut text = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl\n\
                        10,1,FUTIDX,NIFTY,1483021800,-1,XX,65,5\n"
            .to_string();
        for n in 0..options {
            text += &format!("{},1,OPTIDX,NIFTY,1483021800,{},CE,{lot},5\n", 100 + n, (25000 + 50 * n) * 100);
        }
        self.put(day, &format!("NSE_FO_contract_{}.csv", day.strftime("%d%m%Y")), &text);
    }

    fn closing(&self, day: Date, source: (&str, &str), of: Date, lines: &[&str]) {
        let start = format!("{of},{},{}", source.1, source.0);
        let text: String = lines.iter().map(|l| format!("{start},{l}\n")).collect();
        let name = format!("BhavCopy_{}_{}_0_0_0_{}_F_0000.csv", source.0, source.1, of.strftime("%Y%m%d"));
        self.put(day, &name, &format!("{CLOSING_COLUMNS}\n{text}"));
    }

    /// Everything the exchanges publish for `day`, very small. `of` is the trading day before.
    fn whole_day(&self, day: Date, of: Date) {
        let dmy = |d: Date| d.strftime("%d%m%Y").to_string();
        self.put(
            day,
            &format!("NSE_CM_security_{}.csv", dmy(day)),
            "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,BidIntrvl,DelFlg\n\
             2885,ACME,EQ,ACME LTD,INE002A01018,1,10,N\n\
             2886,GONE,EQ,GONE LTD,INE000A01010,1,10,Y\n",
        );
        self.nse_fo(day, 3, 65);
        self.put(
            day,
            &format!("NSE_CD_contract_{}.csv", dmy(day)),
            "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl,Mltplr\n\
             1200,1,FUTCUR,USDINR,1483021800,-1,XX,1,25000,1000\n",
        );
        self.put(
            day,
            &format!("BSE_EQ_SCRIP_{}.csv", dmy(day)),
            "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,TickSz,Sts\n\
             500325,ACME#,A,ACME LTD,INE002A01018,1,0.05,A\n",
        );
        self.put(
            day,
            &format!("BSE_EQD_CONTRACT_{}.csv", dmy(day)),
            "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl,DcmlstnPric\n\
             823714,1,IF,SENSEX,2026-12-31,0,,20,5,2\n",
        );
        self.put(day, "MCXScrips.bcp", &mcx("7"));
        self.closing(day, ("NSE", "CM"), of, &["2885,INE002A01018,ACME,EQ,,,,100.5,99,,100.5,"]);
        self.closing(
            day,
            ("NSE", "FO"),
            of,
            &[
                "100,,NIFTY,,2026-12-29,25000.00,CE,1.5,1,24900,1.5,65",
                "9,,NIFTY,,2026-12-29,1.00,CE,1.5,1,24900,1.5,65",
            ],
        );
        self.closing(day, ("NSE", "CD"), of, &["1200,,USDINR,,2026-12-29,,,90.1,90,,90.1,5"]);
        self.closing(day, ("BSE", "CM"), of, &["500325,INE002A01018,ACME,A,,,,100.4,99,,100.4,"]);
        self.closing(day, ("BSE", "FO"), of, &["823714,,SENSEX,,2026-12-31,,,85000,84000,84900,85000,20"]);
        self.closing(day, ("MCX", "CO"), of, &["7,,GOLD,,2026-12-31,0,,150000,149000,,150000,5"]);
        let text = "Index Name,Index Date,Closing Index Value\nNifty 50,";
        let name = format!("ind_close_all_{}.csv", dmy(of));
        self.put(day, &name, &format!("{text}{},25000\n", of.strftime("%d-%m-%Y")));
        let text = "Index Name,Index Date,Closing Value\nMCXBULLDEX,";
        self.put(day, &format!("DailyIndexFile{}.csv", dmy(of)), &format!("{text}{},30000\n", dmy(of)));
        self.margin_files(day, day);
        let (name, short) = (of.strftime("%d-%m-%Y"), of.strftime("%d%m%y"));
        let shares = format!("#{name}|IW_{short}|\nNIFTY,65,ACME,10.5\nSENSEX,20,OTHER,3\n##2|13.5\n");
        self.put(day, &format!("IW_{short}"), &shares);
        self.put(day, &format!("IB_{short}"), &format!("#{name}|IB_{short}|\nNIFTY,65,SENSEX,0.5,70,60\n##1|70,60\n"));
        self.put(day, "funds.csv", "code,ledger,ad_hoc\nC1,1000,0\n");
        self.ban_list(day, "1,ACME\n");
        self.volatility(day, of, &[("NIFTY", "0.12"), ("SENSEX", "0.13"), ("ACME", "0.3")]);
        let names = "Date,ISIN,Scrip Name,NSE Symbol,MWPL,Open Interest,Future Equivalent Open Interest";
        let name = format!("combineoi_{}.csv", dmy(of));
        self.put(
            day,
            &name,
            &format!("{names}\n{},INE002A01018,ACME LTD,ACME,1000,970,960\n", of.strftime("%d-%b-%Y")),
        );
    }

    /// The volatilities of the end of `of`, by symbol.
    fn volatility(&self, day: Date, of: Date, lines: &[(&str, &str)]) {
        let names = "Date, Symbol, C, D, E, F, G, H, I, J, K, L, M, N, O, Applicable Annualised Volatility";
        let line = |(symbol, value): &(&str, &str)| {
            format!("{},{symbol}{}, {value}\n", of.strftime("%d-%b-%y"), ",1".repeat(13))
        };
        let lines: String = lines.iter().map(line).collect();
        self.put(day, &format!("fovolt_{}.csv", of.strftime("%d%m%Y")), &format!("{names}\n{lines}"));
    }

    fn ban_list(&self, day: Date, lines: &str) {
        let title = format!("Securities in Ban For Trade Date {}:", day.strftime("%d-%b-%Y"));
        self.put(day, &format!("fo_secban_{}.csv", day.strftime("%d%m%Y")), &format!("{title}\n{lines}"));
    }

    /// Every margin file made on `made_on`, in the folder of `day`.
    fn margin_files(&self, day: Date, made_on: Date) {
        let (ymd, dmy) = (made_on.strftime("%Y%m%d"), made_on.strftime("%d%m%Y"));
        self.span(day, made_on, &format!("nsccl.{ymd}.i01.spn"), "NIFTY");
        self.span(day, made_on, &format!("nsccl_x.{ymd}.i01.spn"), "USDINR");
        self.span(day, made_on, &format!("BSERISK{ymd}-00.spn"), "SENSEX");
        self.span(day, made_on, &format!("MCXRPF-{ymd}-01.spn"), "GOLD");
        let line =
            "Sr No.,Symbol,Instrument Type,Normal ELM Margin%,Additional,Total applicable ELM%\n1,ACME,OTH,3.5,0,3.5\n";
        self.put(day, &format!("ael_{dmy}.csv"), line);
        self.put(day, &format!("F_AEL_OPT_CONTRACTS_{dmy}.csv"), "OPTIDX,NIFTY,29-DEC-2026,25000.00,CE,0,4\n");
        self.put(
            day,
            &format!("CDSael_{dmy}.csv"),
            "Sr No.,Pair,Futures,Spread,Short options\n1,USDINR,1.5,0.9,1.25\n",
        );
        let line = "20,ACME,EQ,INE002A01018,6.51,0.00,12.50,3.50,0.00,16.00\n";
        self.put(day, &format!("C_VAR1_{dmy}_1.DAT"), &format!("10,{dmy},0.00,0000001\n{line}"));
        let line = format!("{},1,FUTCOM,GOLD,31-DEC-2026,1,5,20,2,2,0,0,1,1,20\n", made_on.strftime("%d-%m-%Y"));
        let name = format!("Margin Detail Report {ymd}.csv");
        self.put(day, &name, &format!("a,b,c,d,e,f,g,h,i,j,k,l,m,n,o\n{line}"));
    }

    /// A SPAN file with one future.
    fn span(&self, day: Date, made_on: Date, name: &str, symbol: &str) {
        let losses = "<a>100</a>".repeat(16);
        let text = format!(
            "<spanFile><date>{}</date><futPf><pfId>1</pfId><pfCode>{symbol}</pfCode><fut><cId>4</cId><pe>20261229</pe>\
             <p>1000</p><cvf>1</cvf><ra>{losses}<d>1</d></ra></fut></futPf><ccDef><cc>{symbol}</cc><pfLink>\
             <pfCode>{symbol}</pfCode><pfType>FUT</pfType></pfLink></ccDef></spanFile>",
            made_on.strftime("%Y%m%d")
        );
        self.put(day, name, &text);
    }
}

/// MCX's contract file with one gold future.
fn mcx(token: &str) -> String {
    let mut fields = vec![""; 118];
    let gold = [(7, "GOLD"), (21, "1"), (54, "FUTCOM"), (55, "1798761599"), (63, "10"), (78, "1000.0000")];
    for (at, value) in gold.into_iter().chain([(6, token)]) {
        fields[at - 1] = value;
    }
    fields.join(",") + "\n"
}

async fn load(pool: &PgPool, files: &Files, day: Date) -> Report {
    try_load(pool, files, day, false).await.unwrap()
}

async fn try_load(pool: &PgPool, files: &Files, day: Date, accept_doubtful: bool) -> Result<Report, LoadError> {
    let kept = files.0.join("kept");
    load_day(&mut pool.acquire().await.unwrap(), &files.places(&kept, None), day, accept_doubtful).await
}

async fn read(pool: &PgPool, today: Date) -> Snapshot {
    read_snapshot(&mut pool.acquire().await.unwrap(), today).await.unwrap()
}

fn state(report: &Report, segment: Segment) -> DayState {
    report.segments.iter().find(|s| s.segment == segment).unwrap().state
}

/// The part of the printed result about one file.
fn about(report: &Report, label: &str) -> String {
    let text = report.to_string();
    let from = text.find(&format!("\n  {label}  ")).unwrap_or_else(|| panic!("no {label} in\n{text}"));
    let lines: Vec<&str> = text[from + 1..].lines().collect();
    let more = lines[1..].iter().take_while(|l| l.starts_with("      "));
    [lines[0]].into_iter().chain(more.copied()).collect::<Vec<_>>().join("\n")
}

/// The content of every table, with the times at which rows were written.
async fn everything(pool: &PgPool) -> Vec<String> {
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT format('SELECT %L || t::text FROM %I.%I t', tablename, schemaname, tablename) FROM pg_tables
         WHERE schemaname IN ('reference', 'day_cycle', 'margin', 'limits') AND tablename NOT LIKE '%_version'",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let mut out = Vec::new();
    for table in tables {
        out.extend(sqlx::query_scalar::<_, String>(sqlx::AssertSqlSafe(table)).fetch_all(pool).await.unwrap());
    }
    out.sort();
    out
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_whole_day_loads_for_all_segments_and_every_line_is_counted(pool: PgPool) {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.whole_day(TUESDAY, MONDAY);
    files.put(TUESDAY, "notes.txt", "x");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(report.is_good());
    for s in &report.segments {
        assert_eq!((s.state, &s.notes), (DayState::Ready, &vec![]), "{}\n{report}", s.segment);
    }
    assert!(about(&report, "NSE cash contracts").contains("loaded 1 of 2 lines"), "{report}");
    assert!(about(&report, "NSE cash contracts").contains("1 left out: marked as deleted by the exchange"), "{report}");
    let prices = about(&report, "NSE F&O closing prices");
    assert!(prices.contains("loaded 1 of 2 lines") && prices.contains("1 left out"), "{report}");
    assert_eq!(report.unused, ["notes.txt: not a file we know"]);
    assert_eq!(report.warnings, [NO_OPENING]);

    let day = read(&pool, TUESDAY).await;
    let close = |segment, token| {
        let contract = day.days[&segment].by_token(token).unwrap();
        contract.closing.as_ref().and_then(|c| c.close)
    };
    assert_eq!(close(NseFo, 100), Some(dec!(1.5)));
    assert_eq!((close(Mcx, 7), close(NseCurrency, 1200)), (Some(dec!(150000)), Some(dec!(90.1))));
    let share = |segment, token| day.days[&segment].by_token(token).unwrap().underlying_id;
    assert_eq!(share(NseCash, 2885), share(BseCash, 500325), "one share on two exchanges is one underlying");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn loading_the_same_day_again_changes_nothing(pool: PgPool) {
    let files = Files::new();
    files.holidays("25-Dec-2026");
    files.list("clients.csv", "code,name,status,pan,broker_account,trade_ids\nC1,One,open,ABCDE1234F,,T1\n");
    files.whole_day(TUESDAY, MONDAY);
    load(&pool, &files, TUESDAY).await;
    let before = everything(&pool).await;
    let report = load(&pool, &files, TUESDAY).await;
    assert!(report.files.iter().all(|f| f.outcome == Outcome::Unchanged), "{report}");
    assert!(report.is_good() && report.segments.iter().all(|s| s.state == DayState::Ready));
    assert_eq!(before, everything(&pool).await);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_missing_file_touches_only_its_own_segment(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.remove(TUESDAY, "NSE_FO_contract_29122026.csv");
    files.remove(TUESDAY, "BhavCopy_NSE_CM_0_0_0_20261228_F_0000.csv");
    files.remove(TUESDAY, "DailyIndexFile28122026.csv");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(!report.is_good());
    assert_eq!(state(&report, NseFo), DayState::NotReady);
    assert_eq!((state(&report, NseCash), state(&report, Mcx)), (DayState::ReadyWithGaps, DayState::ReadyWithGaps));
    assert_eq!(state(&report, BseCash), DayState::Ready);
    let text = report.to_string();
    assert!(text.contains("NSE F&O       not ready: its contracts are missing"), "{text}");
    assert!(text.contains("ready with gaps: the closing prices of 28 Dec 2026 are missing"), "{text}");
    let day = read(&pool, TUESDAY).await;
    assert!(!day.days.contains_key(&NseFo));
    assert!(day.days[&NseCash].by_token(2885).unwrap().closing.is_none());

    // the closing prices that had to wait are loaded once the contracts are there
    files.nse_fo(TUESDAY, 3, 65);
    let report = load(&pool, &files, TUESDAY).await;
    assert_eq!(state(&report, NseFo), DayState::Ready);
    assert!(read(&pool, TUESDAY).await.days[&NseFo].by_token(100).unwrap().closing.is_some());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_file_for_another_date_is_refused_and_both_dates_are_named(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.remove(TUESDAY, "BSE_EQ_SCRIP_29122026.csv");
    files.put(TUESDAY, "BSE_EQ_SCRIP_24122026.csv", "x");
    // the name says Monday and the lines say Thursday
    files.closing(
        TUESDAY,
        ("NSE", "FO"),
        date(2026, 12, 24),
        &["100,,NIFTY,,2026-12-29,25000.00,CE,1.5,1,24900,1.5,65"],
    );
    let folder = files.0.join(TUESDAY.to_string());
    let name = |ymd| folder.join(format!("BhavCopy_NSE_FO_0_0_0_{ymd}_F_0000.csv"));
    std::fs::rename(name("20261224"), name("20261228")).unwrap();

    let report = load(&pool, &files, TUESDAY).await;
    assert_eq!((state(&report, BseCash), state(&report, NseFo)), (DayState::NotReady, DayState::ReadyWithGaps));
    assert!(about(&report, "BSE cash contracts").contains("it is for 24 Dec 2026 and not for 29 Dec 2026"), "{report}");
    let prices = about(&report, "NSE F&O closing prices");
    assert!(prices.contains("REFUSED") && prices.contains("for 24 Dec 2026 and not for 28 Dec 2026"), "{report}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn the_contract_file_of_an_earlier_day_loads_with_a_warning(pool: PgPool) {
    let files = Files::new();
    files.put(MONDAY, "MCXScrips.bcp", &mcx("7"));
    files.put(TUESDAY, "MCXScrips.bcp", &mcx("7"));
    load(&pool, &files, MONDAY).await;
    let report = load(&pool, &files, TUESDAY).await;
    assert_eq!(state(&report, Mcx), DayState::ReadyWithGaps);
    assert!(about(&report, "MCX contracts").contains("it is the same file as on 28 Dec 2026, so it may be old"));
    assert!(report.warnings.contains(&"MCX contracts: the same file as on 28 Dec 2026".to_string()));

    // a file may be dated a day early, so the date alone does not show that it is Monday's
    files.nse_fo(MONDAY, 3, 65);
    load(&pool, &files, MONDAY).await;
    let (monday, tuesday) = (files.0.join("2026-12-28"), files.0.join("2026-12-29"));
    std::fs::copy(monday.join("NSE_FO_contract_28122026.csv"), tuesday.join("NSE_FO_contract_28122026.csv")).unwrap();
    let report = load(&pool, &files, TUESDAY).await;
    assert!(report.warnings.contains(&"NSE F&O contracts: the same file as on 28 Dec 2026".to_string()), "{report}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_few_bad_lines_do_not_stop_the_rest_and_too_many_do(pool: PgPool) {
    let files = Files::new();
    files.nse_fo(TUESDAY, 199, 65);
    let path = files.0.join("2026-12-29/NSE_FO_contract_29122026.csv");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, format!("{text}9001,1,OPTIDX,NIFTY,1483021800,100,??,65,5\n")).unwrap();
    let report = load(&pool, &files, TUESDAY).await;
    let contracts = about(&report, "NSE F&O contracts");
    assert!(contracts.contains("loaded 200 of 201 lines"), "{report}");
    assert!(contracts.contains("1 cannot be read: an option is neither call nor put (first on line 202)"), "{report}");

    let bad = "9001,1,OPTIDX,NIFTY,1483021800,100,??,65,5\n".repeat(3);
    std::fs::write(&path, format!("{text}{bad}")).unwrap();
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "NSE F&O contracts").contains("3 of its 203 lines cannot be read"), "{report}");
    assert!(!report.is_good());
    assert_eq!(state(&report, NseFo), DayState::ReadyWithGaps, "the file from before stays in use");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_file_that_is_far_too_short_is_refused_until_a_person_accepts_it(pool: PgPool) {
    let files = Files::new();
    files.nse_fo(MONDAY, 100, 65);
    files.nse_fo(TUESDAY, 20, 65);
    load(&pool, &files, MONDAY).await;
    let report = load(&pool, &files, TUESDAY).await;
    let contracts = about(&report, "NSE F&O contracts");
    assert!(contracts.contains("it has 21 lines, fewer than half of the 101 in the last file"), "{report}");
    assert_eq!(state(&report, NseFo), DayState::NotReady);
    assert_eq!(read(&pool, TUESDAY).await.days[&NseFo].date, MONDAY, "the earlier day stays in use");

    let report = try_load(&pool, &files, TUESDAY, true).await.unwrap();
    assert!(about(&report, "NSE F&O contracts").contains("accepted by hand, although it has 21 lines"), "{report}");
    assert!(about(&report, "NSE F&O contracts").contains("0 new, 0 changed, 80 ended"), "{report}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_corrected_file_replaces_what_the_wrong_one_gave(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    load(&pool, &files, TUESDAY).await;
    let id = read(&pool, TUESDAY).await.days[&NseFo].by_token(100).unwrap().id;
    files.nse_fo(TUESDAY, 3, 75);
    let report = load(&pool, &files, TUESDAY).await;
    let loaded: Vec<String> =
        report.files.iter().filter(|f| f.outcome != Outcome::Unchanged).map(|f| f.input.label()).collect();
    // the last two go by the names in the contracts
    assert_eq!(loaded, ["NSE F&O contracts", "NSE F&O closing prices", "Volatility of the indices"]);
    let day = read(&pool, TUESDAY).await;
    let contract = day.days[&NseFo].by_token(100).unwrap();
    assert_eq!((contract.id, contract.terms.lot_size), (id, 75));
    assert_eq!(contract.closing.as_ref().unwrap().close, Some(dec!(1.5)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_load_can_be_stopped_anywhere_and_started_again(pool: PgPool) {
    let files = Files::new();
    files.whole_day(MONDAY, date(2026, 12, 25));
    load(&pool, &files, MONDAY).await;
    files.whole_day(TUESDAY, MONDAY);
    files.nse_fo(TUESDAY, 2000, 65);
    let kept = files.0.join("kept");
    let mut stopped = 0;
    for after in (0..).map(|n| Duration::from_millis(4 * n)) {
        let mut own = pool.acquire().await.unwrap().detach();
        let places = files.places(&kept, None);
        let result = tokio::time::timeout(after, load_day(&mut own, &places, TUESDAY, false)).await;
        match result {
            // the server learns a moment later that the connection is gone, and with it the lock
            Ok(Err(LoadError::Busy)) => continue,
            Ok(done) => {
                assert!(done.unwrap().segments.iter().all(|s| s.state == DayState::Ready));
                break;
            }
            Err(_) => {
                stopped += 1;
                let options: Vec<i64> = sqlx::query_scalar(
                    "SELECT count(*) FROM reference.contract_version WHERE segment = 'NSEFO' AND last_day IS NULL",
                )
                .fetch_all(&pool)
                .await
                .unwrap();
                assert!(options == [4] || options == [2001], "half a file is stored: {options:?}");
                assert_eq!(read(&pool, MONDAY).await.days[&NseFo].contracts().len(), 4);
            }
        }
    }
    assert!(stopped > 3, "the load was stopped only {stopped} times");
    assert_eq!(read(&pool, TUESDAY).await.days[&NseFo].contracts().len(), 2001);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn a_holiday_closes_its_segments_and_moves_the_day_of_the_closing_prices(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    let report = load(&pool, &files, TUESDAY).await;
    let warning = "NSE cash: no holiday list for 2026 is loaded, so every weekday counts as open";
    assert!(report.warnings.contains(&warning.to_string()), "{report}");

    // Monday was a holiday for shares, so Thursday's closing prices are wanted
    files.holidays("28-Dec-2026");
    let report = load(&pool, &files, TUESDAY).await;
    assert_eq!(report.warnings, [NO_OPENING]);
    assert_eq!(state(&report, NseCash), DayState::ReadyWithGaps);
    let prices = about(&report, "NSE cash closing prices");
    assert!(prices.contains("it is for 28 Dec 2026 and not for 25 Dec 2026"), "{report}");
    assert_eq!((state(&report, Mcx), state(&report, NseCurrency)), (DayState::Ready, DayState::Ready));

    // and now Tuesday itself is one
    files.holidays("29-Dec-2026");
    let report = load(&pool, &files, TUESDAY).await;
    assert_eq!((state(&report, NseCash), state(&report, Mcx)), (DayState::Closed, DayState::Ready));
    assert!(report.to_string().contains("NSE cash      closed: A holiday"), "{report}");
    assert!(!read(&pool, TUESDAY).await.days.contains_key(&NseCash));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn clients_that_share_a_pan_or_a_trade_id_stop_the_whole_list(pool: PgPool) {
    let files = Files::new();
    let names = "code,name,status,pan,broker_account,trade_ids";
    files.list("broker-accounts.csv", "code,name,pan\nB1,House,FGHIJ5678K\n");
    files.list("clients.csv", &format!("{names}\nC1,One,open,ABCDE1234F,,T1\nC2,Two,open,,B1,T2 T3\n"));
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Clients").contains("loaded 2 of 2 lines"), "{report}");

    let clash = "C1,One,open,ABCDE1234F,,T1\nC2,Two,open,,B1,T2\nC3,Three,open,ABCDE1234F,,T2\n";
    files.list("clients.csv", &format!("{names}\n{clash}"));
    let report = load(&pool, &files, TUESDAY).await;
    let clients = about(&report, "Clients");
    assert!(clients.contains("REFUSED"), "{report}");
    assert!(clients.contains("client C1 and client C3 both have the PAN ending in …234F"), "{report}");
    assert!(clients.contains("clients C2 and C3 both have the trade ID T2"), "{report}");
    assert!(!report.to_string().contains("ABCDE1234F"));
    let clients = read(&pool, TUESDAY).await.clients;
    assert_eq!((clients.len(), clients[1].trade_ids.len()), (2, 2));
    let kept = everything(&pool).await.concat();
    let remarks = "SELECT count(*) FROM day_cycle.input_file WHERE remarks::text LIKE '%ABCDE1234F%'";
    assert_eq!(sqlx::query_scalar::<_, i64>(remarks).fetch_one(&pool).await.unwrap(), 0);
    assert!(kept.contains("234F"));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r2_a_day_without_its_own_funds_goes_on_with_the_last_ones(pool: PgPool) {
    let files = Files::new();
    files.whole_day(MONDAY, date(2026, 12, 24));
    files.put(MONDAY, "funds.csv", "code,ledger,ad_hoc\nC1,1000.50,500\nC9,7,\n");
    let report = load(&pool, &files, MONDAY).await;
    assert!(about(&report, "Funds").contains("2 left out: not in the client list: C1, C9"), "{report}");

    // the clients come later than their funds
    files.list("clients.csv", "code,name,status,pan,broker_account,trade_ids\nC1,One,open,ABCDE1234F,,T1\n");
    let report = load(&pool, &files, MONDAY).await;
    assert!(about(&report, "Funds").contains("loaded 1 of 2 lines"), "{report}");
    let total = async |day| {
        let funds = reference::read_funds(&mut pool.acquire().await.unwrap(), day).await.unwrap();
        (funds.of, funds.by_client.get("C1").map(|f| f.total()))
    };
    assert_eq!(total(MONDAY).await, (Some(MONDAY), Some(dec!(1500.50))));

    files.whole_day(TUESDAY, MONDAY);
    files.remove(TUESDAY, "funds.csv");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Funds").contains("missing"), "{report}");
    assert!(report.is_good(), "{report}");
    assert_eq!(total(TUESDAY).await, (Some(MONDAY), Some(dec!(1500.50))));

    // the file of the day before, put into the new folder
    files.put(TUESDAY, "funds.csv", "code,ledger,ad_hoc\nC1,1000.50,500\nC9,7,\n");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Funds").contains("the same file as on 28 Dec 2026"), "{report}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_list_of_limits_with_a_bad_line_leaves_the_one_before_in_use(pool: PgPool) {
    let files = Files::new();
    let names = "client,broker_account,segment,margin_used_percent,loss_percent,gross_exposure,net_exposure,position,\
                 open_interest,delta_open_interest,warn_percent";
    files.list("limits.csv", &format!("{names}\n,,,80,10,,,,,,\nC1,,NSEFO,,5,,,,,,\n"));
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Limits").contains("loaded"), "{report}");
    let stored = async || {
        let sql = "SELECT count(*) FROM limits.client_limit";
        sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool).await.unwrap()
    };
    assert_eq!(stored().await, 3);
    files.list("limits.csv", &format!("{names}\n,,,eighty,10,,,,,,\nC1,,NSEFO,,5,,,,,,\n"));
    let report = load(&pool, &files, TUESDAY).await;
    let limits = about(&report, "Limits");
    assert!(limits.contains("REFUSED") && limits.contains("margin_used_percent: it is not a number"), "{report}");
    assert_eq!(stored().await, 3);
    files.list("limits.csv", &format!("{names}\n,,,70,,,,,,,\n"));
    load(&pool, &files, TUESDAY).await;
    assert_eq!(stored().await, 1);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r16_the_banned_stocks_and_the_open_interest_of_a_day_are_loaded(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Stocks in the ban period").contains("1 stock: ACME"), "{report}");
    assert!(about(&report, "Market open interest").contains("loaded"), "{report}");
    assert!(!report.to_string().contains("Delta OI"), "only a desk with a limit on it needs that: {report}");
    let count = async |sql: &'static str| sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool).await.unwrap();
    assert_eq!(count("SELECT count(*) FROM limits.ban_list WHERE symbols = '{ACME}'").await, 1);
    assert_eq!(count("SELECT count(*) FROM limits.open_interest WHERE trading_day = '2026-12-28'").await, 1);

    // a list that is not whole leaves the one before in use, and NIL takes the ban away
    files.ban_list(TUESDAY, "1,ACME\nsee the note\n");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Stocks in the ban period").contains("REFUSED"), "{report}");
    assert_eq!(count("SELECT count(*) FROM limits.ban_list WHERE symbols = '{ACME}'").await, 1);
    files.ban_list(TUESDAY, "NIL\n");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Stocks in the ban period").contains("no stock"), "{report}");
    assert_eq!(count("SELECT count(*) FROM limits.ban_list WHERE symbols = '{}'").await, 1);

    files.list("own-bans.csv", "symbol\nacme\n");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Stocks banned by the desk").contains("1 stock: ACME"), "{report}");
    files.list("own-bans.csv", "symbol\n");
    load(&pool, &files, TUESDAY).await;
    assert_eq!(count("SELECT count(*) FROM limits.own_ban").await, 0);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r25_the_volatilities_of_the_indices_and_the_desk_s_own_limits_are_loaded(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    let names = "client,broker_account,index,net_crore,gross_crore,end_of_day_net_crore,end_of_day_gross_crore";
    files.list("index-limits.csv", &format!("{names}\n,,,4000,,1000,\nC1,,NIFTY,500,,,\n"));
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Volatility of the indices").contains("loaded"), "{report}");
    assert!(about(&report, "Limits on index options").contains("2 lines"), "{report}");
    let volatilities = async || {
        let sql = "SELECT trading_day::text, symbol, per_year FROM limits.volatility ORDER BY symbol";
        sqlx::query_as::<_, (String, String, f64)>(sql).fetch_all(&pool).await.unwrap()
    };
    let line = |symbol: &str, per_year| ("2026-12-28".to_string(), symbol.to_string(), per_year);
    assert_eq!(volatilities().await, [line("NIFTY", 0.12), line("SENSEX", 0.13)], "a share needs none");
    files.volatility(TUESDAY, MONDAY, &[("NIFTY", "0.14"), ("ACME", "0.3")]);
    load(&pool, &files, TUESDAY).await;
    assert_eq!(volatilities().await, [line("NIFTY", 0.14)], "a corrected file replaces the first one");

    // more than the exchanges allow is a mistake, so the list from before stays
    let stored = async || {
        let sql = "SELECT count(*) FROM limits.index_limit";
        sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool).await.unwrap()
    };
    files.list("index-limits.csv", &format!("{names}\n,,,40000,,1000,\n"));
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Limits on index options").contains("REFUSED"), "{report}");
    assert_eq!(stored().await, 2);
    files.list("index-limits.csv", &format!("{names}\n"));
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Limits on index options").contains("none, so those of the exchanges count"), "{report}");
    assert_eq!(stored().await, 0);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r28_the_rules_of_the_desk_are_loaded_as_a_whole(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    let names = "name,figure,condition,severity,clients,broker_accounts,underlyings,message";
    files.list(
        "rules.csv",
        &format!("{names}\nLoss,mtm,< -5000,breach,,,,Call\nDelta,underlying_delta,> 5,,,,NIFTY,\n"),
    );
    let report = load(&pool, &files, TUESDAY).await;
    assert!(about(&report, "Rules of the desk").contains("2 rules"), "{report}");
    let stored = async || {
        let sql = "SELECT count(*) FROM limits.rule";
        sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool).await.unwrap()
    };
    files.list("rules.csv", &format!("{names}\nLoss,mtm,< -5000,,,,,\nDelta,delta,> 5,,,,,\n"));
    let report = load(&pool, &files, TUESDAY).await;
    let refused = about(&report, "Rules of the desk");
    assert!(refused.contains("REFUSED") && refused.contains("line 3: figure: there is no such figure"), "{report}");
    assert_eq!(stored().await, 2, "those from before stay");
    files.list("rules.csv", &format!("{names}\n"));
    load(&pool, &files, TUESDAY).await;
    assert_eq!(stored().await, 0);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r25_a_volatility_that_came_before_the_contracts_is_not_lost(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.remove(TUESDAY, "NSE_FO_contract_29122026.csv");
    load(&pool, &files, TUESDAY).await;
    let symbols = async || {
        let sql = "SELECT symbol FROM limits.volatility ORDER BY symbol";
        sqlx::query_scalar::<_, String>(sql).fetch_all(&pool).await.unwrap()
    };
    assert_eq!(symbols().await, ["SENSEX"], "nobody knows the other index yet");
    files.nse_fo(TUESDAY, 3, 65);
    load(&pool, &files, TUESDAY).await;
    assert_eq!(symbols().await, ["NIFTY", "SENSEX"]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r24_the_delta_open_interest_of_both_members_is_loaded_under_the_day_it_is_of(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    let names = "Date,Clearing member,Trading member,Client,Symbol,Limit,Open interest";
    let line = |quantity| format!("{names}\n28-DEC-2026,M1,T1,T1,ACME,0,{quantity}\n");
    files.put(TUESDAY, "F_CM_DELOI_28122026.csv", &line("-1250.5"));
    files.put(TUESDAY, "F_TM_DELOI_M1_28122026.csv", &line("1250"));
    let report = load(&pool, &files, TUESDAY).await;
    for member in ["clearing", "trading"] {
        let label = format!("Delta OI, {member} member");
        assert!(about(&report, &label).contains("loaded"), "{report}");
    }
    let sql = "SELECT count(DISTINCT member) FROM limits.delta_open_interest WHERE trading_day = '2026-12-28'";
    assert_eq!(sqlx::query_scalar::<_, i64>(sql).fetch_one(&pool).await.unwrap(), 2);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn two_loads_do_not_run_at_the_same_time(pool: PgPool) {
    let files = Files::new();
    let mut other = pool.acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock(1)").execute(&mut *other).await.unwrap();
    assert!(matches!(try_load(&pool, &files, TUESDAY, false).await, Err(LoadError::Busy)));
    sqlx::query("SELECT pg_advisory_unlock(1)").execute(&mut *other).await.unwrap();
    assert!(try_load(&pool, &files, TUESDAY, false).await.is_ok());
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e1_margin_files_of_the_day_before_are_used_until_the_day_has_its_own(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    std::fs::remove_file(files.0.join("2026-12-29/nsccl.20261229.i01.spn")).unwrap();
    files.span(TUESDAY, MONDAY, "nsccl.20261228.s.spn", "NIFTY");
    load(&pool, &files, TUESDAY).await;
    let kept = files.0.join("kept");
    let state = async || {
        let day = read(&pool, TUESDAY).await;
        let choices = margin::Choices::read(&mut pool.acquire().await.unwrap(), &day).await.unwrap();
        let bases = choices.load(&kept, Arc::new(day));
        let check = bases.checks().into_iter().find(|c| c.name == "NSE F&O margin files").unwrap();
        (bases.newest.segments[&NseFo].file.clone().unwrap(), check)
    };
    let (file, check) = state().await;
    assert!(file.is_old && check.state == kernel::State::Warning, "{check:?}");

    files.span(TUESDAY, TUESDAY, "nsccl.20261229.i01.spn", "NIFTY");
    files.span(TUESDAY, TUESDAY, "nsccl.20261229.i02.spn", "NIFTY");
    let report = load(&pool, &files, TUESDAY).await;
    let loaded = report.files.iter().filter(|f| f.outcome != Outcome::Unchanged).count();
    assert_eq!(loaded, 2, "{report}");
    let (file, check) = state().await;
    assert!(!file.is_old && check.state == kernel::State::Ok, "{check:?}");
    assert!(check.detail.starts_with("nsccl.20261229.i02.spn, for the peak nsccl.20261229.i01.spn"), "{check:?}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn r11_an_index_with_a_share_that_has_no_futures_is_named(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    load(&pool, &files, TUESDAY).await;
    let day = read(&pool, TUESDAY).await;
    let choices = margin::Choices::read(&mut pool.acquire().await.unwrap(), &day).await.unwrap();
    let bases = choices.load(&files.0.join("kept"), Arc::new(day));
    let check = bases.checks().into_iter().find(|c| c.name == "BSE F&O margin files").unwrap();
    // the files are of the evening before, as they always are
    let expected = "BSERISK20261229-00.spn; IW_281226; IB_281226; \
                    no cross margin against the shares of NIFTY: not known are ACME; \
                    no cross margin against the shares of SENSEX: not known are OTHER";
    assert_eq!((check.state, check.detail.as_str()), (kernel::State::Warning, expected));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_damaged_margin_file_is_refused_and_the_one_in_use_stays(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    load(&pool, &files, TUESDAY).await;
    files.put(TUESDAY, "nsccl.20261229.i02.spn", "<spanFile><date>20261229</date><futPf>");
    files.span(TUESDAY, MONDAY, "nsccl.20261229.i03.spn", "NIFTY");
    files.span(TUESDAY, date(2026, 12, 24), "nsccl.20261224.s.spn", "NIFTY");
    let report = load(&pool, &files, TUESDAY).await;
    let text = report.to_string();
    for reason in
        ["it ends in the middle", "it is of 28 Dec 2026, and its name says 29 Dec 2026", "it is for 24 Dec 2026"]
    {
        assert!(text.contains(reason), "no {reason:?} in\n{text}");
    }
    let mut db = pool.acquire().await.unwrap();
    let stored = margin::day_files::stored(&mut db, date(2026, 12, 1), TUESDAY).await.unwrap();
    let nse: Vec<_> = stored.iter().filter(|f| f.name.starts_with("nsccl.")).map(|f| f.name.as_str()).collect();
    assert_eq!(nse, ["nsccl.20261229.i01.spn"]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e2_a_margin_file_whose_copy_is_gone_or_replaced_is_stored_again(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    load(&pool, &files, TUESDAY).await;
    let kept = files.0.join("kept");
    let rates = async || {
        let mut db = pool.acquire().await.unwrap();
        let stored = margin::day_files::stored(&mut db, TUESDAY, TUESDAY).await.unwrap();
        let file = stored.into_iter().find(|f| f.name.starts_with("C_VAR1")).unwrap();
        margin::day_files::read(&kept, &file).map(|bytes| (file.name, bytes))
    };
    let first = rates().await.unwrap();
    std::fs::remove_dir_all(&kept).unwrap();
    assert!(rates().await.is_err());
    load(&pool, &files, TUESDAY).await;
    assert_eq!(rates().await.unwrap(), first);

    // the same number once more, packed: the newer one of the two counts
    let text = "10,29122026,0.00,0000001\n20,ACME,EQ,INE002A01018,6.51,0.00,12.50,3.50,0.00,99.00\n";
    let mut packed = GzEncoder::new(Vec::new(), Compression::fast());
    packed.write_all(text.as_bytes()).unwrap();
    let packed_name = "C_VAR1_29122026_1.DAT.gz";
    let of_the_day = files.0.join(TUESDAY.to_string());
    std::fs::write(of_the_day.join(packed_name), packed.finish().unwrap()).unwrap();
    let made_at = |name: &str, minutes: u64| {
        let file = File::options().write(true).open(of_the_day.join(name)).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_798_500_000 + minutes * 60)).unwrap();
    };
    made_at(&first.0, 0);
    made_at(packed_name, 5);
    load(&pool, &files, TUESDAY).await;
    assert_eq!(rates().await.unwrap(), (packed_name.to_string(), text.as_bytes().to_vec()));
    made_at(&first.0, 10);
    let report = load(&pool, &files, TUESDAY).await;
    assert_eq!(rates().await.unwrap(), first, "it is loaded again although the journal knows it");
    assert_eq!(report.unused, [format!("{packed_name}: not needed for Cash margin rates")]);
    let report = load(&pool, &files, TUESDAY).await;
    assert!(report.files.iter().all(|f| f.outcome == Outcome::Unchanged), "{report}");
}

/// How the made-up broker writes the opening positions.
const OPENING: &str = "
    file = open_%d%m%Y.csv
    fields = 10
    client = 1
    symbol = 2
    series = 3
    expiry = 4 as %d-%m-%Y
    strike = 5
    option type = 6
    bought = 7
    bought value = 8
    sold = 9
    sold value = 10";

async fn load_with_opening(pool: &PgPool, files: &Files, accept_doubtful: bool) -> Report {
    let layout = Layout::read(OPENING).unwrap();
    let mut db = pool.acquire().await.unwrap();
    let kept = files.0.join("kept");
    load_day(&mut db, &files.places(&kept, Some(&layout)), TUESDAY, accept_doubtful).await.unwrap()
}

/// Of Tuesday: who holds how many, and what they cost.
async fn held(pool: &PgPool) -> Vec<(String, i64, Decimal)> {
    let opening = read_opening(&mut pool.acquire().await.unwrap(), TUESDAY).await.unwrap();
    opening.map_or(vec![], |o| o.lines.into_iter().map(|l| (l.client, l.quantity, l.cost)).collect())
}

async fn load_number(pool: &PgPool) -> Option<i64> {
    positions::opening_load(&mut pool.acquire().await.unwrap(), TUESDAY).await.unwrap()
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn o1_the_broker_s_file_opens_the_day_that_its_name_carries(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.put(TUESDAY, "open_28122026.csv", "C1,ACME,EQ,,,,1,100,,\n");
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("it is for 28 Dec 2026 and not for 29 Dec 2026"), "{report}");
    assert_eq!(held(&pool).await, []);

    let all = "C1,ACME,EQ,,,,5,500,,\nC1,NIFTY,,29-12-2026,25000,CE,,,65,130\nC2,GOLD,,31-12-2026,,,1,150000,,\n";
    files.put(TUESDAY, "open_29122026.csv", all);
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("loaded 3 of 3 lines (open_29122026.csv)"), "{report}");
    let expected = [("C1", 5, dec!(500)), ("C1", -65, dec!(-130)), ("C2", 1, dec!(150000))];
    assert_eq!(held(&pool).await, expected.map(|(client, quantity, cost)| (client.to_string(), quantity, cost)));
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn o5_a_corrected_file_replaces_the_earlier_one_and_the_same_file_changes_nothing(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.put(TUESDAY, "open_29122026.csv", "C1,ACME,EQ,,,,5,500,,\nC2,ACME,EQ,,,,1,100,,\n");
    load_with_opening(&pool, &files, false).await;
    let first = load_number(&pool).await;
    let report = load_with_opening(&pool, &files, false).await;
    assert!(report.files.iter().all(|f| f.outcome == Outcome::Unchanged), "{report}");
    assert_eq!(load_number(&pool).await, first);

    files.put(TUESDAY, "open_29122026.csv", "C1,ACME,EQ,,,,6,600,,\n");
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("loaded 1 of 1 lines"), "{report}");
    assert_ne!(load_number(&pool).await, first);
    assert_eq!(held(&pool).await, [("C1".to_string(), 6, dec!(600))]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e5_a_missing_opening_file_is_named(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("missing") && !report.is_good(), "{report}");
    let report = load(&pool, &files, TUESDAY).await;
    assert!(report.warnings.contains(&NO_OPENING.to_string()), "{report}");
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e6_a_doubtful_opening_file_is_refused_until_a_person_accepts_it(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.put(TUESDAY, "open_29122026.csv", "C1,ACME,EQ,,,,5,500,,\nC2,ACME,EQ,,,,many,100,,\n");
    let report = load_with_opening(&pool, &files, false).await;
    let opening = about(&report, "Opening positions");
    assert!(opening.contains("REFUSED") && opening.contains("1 of its 2 lines cannot be read"), "{report}");
    assert!(opening.contains("the bought quantity is not a number (first on line 2)"), "{report}");
    assert_eq!(held(&pool).await, []);

    let report = load_with_opening(&pool, &files, true).await;
    assert!(about(&report, "Opening positions").contains("accepted by hand"), "{report}");
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("the same as before"), "accepted once is enough\n{report}");
    assert_eq!(held(&pool).await, [("C1".to_string(), 5, dec!(500))]);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn e7_a_position_without_a_contract_is_listed_until_the_contract_comes(pool: PgPool) {
    let files = Files::new();
    files.whole_day(TUESDAY, MONDAY);
    files.remove(TUESDAY, "MCXScrips.bcp");
    files.put(TUESDAY, "open_29122026.csv", "C1,ACME,EQ,,,,5,500,,\nC2,GOLD,,31-12-2026,,,1,150000,,\n");
    let report = load_with_opening(&pool, &files, false).await;
    let line = "line 2 left out: client C2, GOLD 31 Dec 2026 future: no contract has this name";
    assert!(about(&report, "Opening positions").contains(line), "{report}");
    assert!(about(&report, "Opening positions").contains("loaded 1 of 2 lines"), "{report}");
    let opening = read_opening(&mut pool.acquire().await.unwrap(), TUESDAY).await.unwrap().unwrap();
    assert_eq!(opening.unrecognised, ["C2"]);

    files.put(TUESDAY, "MCXScrips.bcp", &mcx("7"));
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("loaded 2 of 2 lines"), "{report}");
    assert_eq!(held(&pool).await.len(), 2);
}

#[sqlx::test(migrations = "../../../migrations")]
#[ignore = "needs a database"]
async fn o4_a_contract_that_has_expired_is_booked_at_the_prices_of_its_last_day(pool: PgPool) {
    let files = Files::new();
    // the option ends on Monday, and Tuesday's load brings the closing prices of that day
    files.put(
        MONDAY,
        "NSE_FO_contract_28122026.csv",
        "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl\n\
         90,1,OPTIDX,NIFTY,1482935400,2480000,CE,65,5\n",
    );
    load(&pool, &files, MONDAY).await;
    files.whole_day(TUESDAY, MONDAY);
    files.closing(TUESDAY, ("NSE", "FO"), MONDAY, &["90,,NIFTY,,2026-12-28,24800.00,CE,101,1,24900,0,65"]);
    files.put(TUESDAY, "open_29122026.csv", "C1,NIFTY,,28-12-2026,24800,CE,65,650,,\n");
    let report = load_with_opening(&pool, &files, false).await;
    assert!(about(&report, "Opening positions").contains("loaded 1 of 1 lines"), "{report}");
    let opening = read_opening(&mut pool.acquire().await.unwrap(), TUESDAY).await.unwrap().unwrap();
    assert_eq!(opening.lines, []);
    assert_eq!((opening.booked[0].client.as_str(), opening.booked[0].amount), ("C1", dec!(5850)), "65 × 100 less 650");
    assert_eq!(opening.booked[0].segment, Some(NseFo));
}
