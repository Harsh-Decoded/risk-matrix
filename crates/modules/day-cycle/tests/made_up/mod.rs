//! A folder with small made-up files in the forms of the exchanges, the broker and the desk.

// every test program uses another part of it
#![allow(dead_code)]

pub mod desk;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use day_cycle::Places;
use jiff::civil::{Date, Weekday};
use positions::Layout;

/// A folder of made-up files that is gone when the test is over.
pub struct Files(pub PathBuf);

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const CLOSING_COLUMNS: &str = "TradDt,Sgmt,Src,FinInstrmId,ISIN,TckrSymb,SctySrs,XpryDt,StrkPric,OptnTp,ClsPric,\
                               PrvsClsgPric,UndrlygPric,SttlmPric,OpnIntrst";

/// NSE makes the contracts of a day on the evening before. `kind` is `FO_contract` or the like.
pub fn nse(kind: &str, day: Date) -> String {
    let mut made_on = day.yesterday().unwrap();
    while matches!(made_on.weekday(), Weekday::Saturday | Weekday::Sunday) {
        made_on = made_on.yesterday().unwrap();
    }
    format!("NSE_{kind}_{}.csv", made_on.strftime("%d%m%Y"))
}

impl Files {
    pub fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let name = format!("load-test-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }

    pub fn places<'a>(&'a self, margin_files: &'a Path, opening: Option<&'a Layout>) -> Places<'a> {
        Places { folder: &self.0, downloads: Path::new("/no/downloads"), margin_files, opening }
    }

    pub fn list(&self, name: &str, text: &str) {
        std::fs::write(self.0.join(name), text).unwrap();
    }

    /// C1 and C2, which the opening files name.
    pub fn clients(&self) {
        let of = |n: u8| format!("C{n},Client {n},open,ABCDE123{n}F,,T{n}\n");
        self.list("clients.csv", &format!("code,name,status,pan,broker_account,trade_ids\n{}{}", of(1), of(2)));
    }

    pub fn put(&self, day: Date, name: &str, text: &str) {
        std::fs::create_dir_all(self.0.join(day.to_string())).unwrap();
        std::fs::write(self.0.join(day.to_string()).join(name), text).unwrap();
    }

    pub fn remove(&self, day: Date, name: &str) {
        std::fs::remove_file(self.0.join(day.to_string()).join(name)).unwrap();
    }

    pub fn holidays(&self, of_shares: &str) {
        let one = |date: &str| format!(r#"[{{"tradingDate":"{date}","description":"A holiday"}}]"#);
        let (shares, new_year) = (one(of_shares), one("01-Jan-2026"));
        self.list(
            "holidays-2026.json",
            &format!(r#"{{"CM":{shares},"FO":{shares},"CD":{new_year},"COM":{new_year}}}"#),
        );
        self.company_actions("");
    }

    /// Until the end of the year, and `lines` more: symbol, purpose and day.
    pub fn company_actions(&self, lines: &str) {
        let last = "OTHER,Dividend - Rs 2 Per Share,31-Dec-2026";
        self.list("cf-ca-equities.csv", &format!("SYMBOL,PURPOSE,EX-DATE\n{lines}{last}\n"));
    }

    /// `options` calls on NIFTY with ever higher strikes, and one future.
    pub fn nse_fo(&self, day: Date, options: usize, lot: u32) {
        let mut text = "FinInstrmId,UndrlygFinInstrmId,FinInstrmNm,TckrSymb,XpryDt,StrkPric,OptnTp,MinLot,BidIntrvl\n\
                        10,1,FUTIDX,NIFTY,1483021800,-1,XX,65,5\n"
            .to_string();
        for n in 0..options {
            text += &format!("{},1,OPTIDX,NIFTY,1483021800,{},CE,{lot},5\n", 100 + n, (25000 + 50 * n) * 100);
        }
        self.put(day, &nse("FO_contract", day), &text);
    }

    pub fn closing(&self, day: Date, source: (&str, &str), of: Date, lines: &[&str]) {
        let start = format!("{of},{},{}", source.1, source.0);
        let text: String = lines.iter().map(|l| format!("{start},{l}\n")).collect();
        let name = format!("BhavCopy_{}_{}_0_0_0_{}_F_0000.csv", source.0, source.1, of.strftime("%Y%m%d"));
        self.put(day, &name, &format!("{CLOSING_COLUMNS}\n{text}"));
    }

    /// Everything the exchanges publish for `day`, very small. `of` is the trading day before.
    pub fn whole_day(&self, day: Date, of: Date) {
        let dmy = |d: Date| d.strftime("%d%m%Y").to_string();
        self.put(
            day,
            &nse("CM_security", day),
            "FinInstrmId,TckrSymb,SctySrs,FinInstrmNm,ISIN,NewBrdLotQty,BidIntrvl,DelFlg\n\
             2885,ACME,EQ,ACME LTD,INE002A01018,1,10,N\n\
             2886,GONE,EQ,GONE LTD,INE000A01010,1,10,Y\n",
        );
        self.nse_fo(day, 3, 65);
        self.put(
            day,
            &nse("CD_contract", day),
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
    pub fn volatility(&self, day: Date, of: Date, lines: &[(&str, &str)]) {
        let names = "Date, Symbol, C, D, E, F, G, H, I, J, K, L, M, N, O, Applicable Annualised Volatility";
        let line = |(symbol, value): &(&str, &str)| {
            format!("{},{symbol}{}, {value}\n", of.strftime("%d-%b-%y"), ",1".repeat(13))
        };
        let lines: String = lines.iter().map(line).collect();
        self.put(day, &format!("fovolt_{}.csv", of.strftime("%d%m%Y")), &format!("{names}\n{lines}"));
    }

    pub fn ban_list(&self, day: Date, lines: &str) {
        let title = format!("Securities in Ban For Trade Date {}:", day.strftime("%d-%b-%Y"));
        self.put(day, &format!("fo_secban_{}.csv", day.strftime("%d%m%Y")), &format!("{title}\n{lines}"));
    }

    /// Every margin file made on `made_on`, in the folder of `day`.
    pub fn margin_files(&self, day: Date, made_on: Date) {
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
    pub fn span(&self, day: Date, made_on: Date, name: &str, symbol: &str) {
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
pub fn mcx(token: &str) -> String {
    let mut fields = vec![""; 118];
    let gold = [(7, "GOLD"), (21, "1"), (54, "FUTCOM"), (55, "1798761599"), (63, "10"), (78, "1000.0000")];
    for (at, value) in gold.into_iter().chain([(6, token)]) {
        fields[at - 1] = value;
    }
    fields.join(",") + "\n"
}

/// How the made-up broker writes the opening positions.
pub const OPENING: &str = "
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
