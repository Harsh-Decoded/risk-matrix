use std::time::Duration;

use jiff::SignedDuration;
use jiff::civil::date;
use kernel::Segment;
use reference::{Closure, Holiday};

use super::*;
use crate::adapters::download::made_up::{
    Exchanges, Folder, Shows, mcx_login, mcx_login_with, nse_login, nse_login_with,
};

const MONDAY: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const CONTRACTS: &str = "nsearchives.nseindia.com/content/fo/NSE_FO_contract_28122026.csv.gz";

struct Desk {
    exchanges: Exchanges,
    folder: Folder,
    downloads: Downloads,
    calendar: Calendar,
}

impl Desk {
    /// Only NSE's futures and options trade, unless `open` says something else.
    async fn new(open: Segment) -> Self {
        let (exchanges, folder) = (Exchanges::open(Shows::Everything).await, Folder::new());
        let closed = Segment::ALL.into_iter().filter(|s| *s != open).flat_map(|segment| {
            [MONDAY, TUESDAY].map(|date| Holiday { segment, date, closure: Closure::Full, occasion: "x".into() })
        });
        let calendar = Calendar::new(closed);
        let downloads = Self::downloads(&exchanges, &folder);
        Self { exchanges, folder, downloads, calendar }
    }

    fn downloads(exchanges: &Exchanges, folder: &Folder) -> Downloads {
        Self::downloads_with(exchanges.secured(&folder.0.join("certificates")), folder)
    }

    fn downloads_with(secured: Secured, folder: &Folder) -> Downloads {
        let of = |name: &str| folder.0.join(name);
        let places = DownloadPlaces {
            by_hand: of("by-hand"),
            downloads: of("downloads"),
            nse_login: of("nse"),
            mcx_login: of("mcx"),
        };
        Downloads::new(places, secured)
    }

    async fn at(&mut self, day: Date, hour: i8, minute: i8) -> Check {
        self.downloads.step(&self.calendar, ist::at(day, hour, minute)).await.unwrap()
    }

    fn has(&self, name: &str) -> bool {
        self.folder.0.join("downloads").join(name).exists()
    }

    fn times(&self, address: &str) -> usize {
        self.exchanges.heard().iter().filter(|h| *h == address).count()
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.folder.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn packed(text: &str) -> Vec<u8> {
    use std::io::Write;
    let mut out = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    out.write_all(text.as_bytes()).unwrap();
    out.finish().unwrap()
}

fn archive(name: &str) -> Vec<u8> {
    use std::io::Write;
    let mut out = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
    out.start_file(name, zip::write::SimpleFileOptions::default()).unwrap();
    out.write_all(b"x").unwrap();
    out.finish().unwrap().into_inner()
}

#[tokio::test]
async fn r24_a_file_is_asked_for_again_until_it_is_there_and_then_no_more() {
    let mut desk = Desk::new(Segment::NseFo).await;
    desk.at(MONDAY, 16, 50).await;
    assert_eq!(desk.times(CONTRACTS), 0, "it cannot be out yet");
    desk.at(MONDAY, 17, 0).await;
    assert_eq!(desk.times(CONTRACTS), 1);
    desk.at(MONDAY, 17, 9).await;
    assert_eq!(desk.times(CONTRACTS), 0, "it was asked for nine minutes ago");
    desk.exchanges.publish(CONTRACTS, packed("x"));
    desk.at(MONDAY, 17, 10).await;
    assert_eq!(desk.times(CONTRACTS), 1);
    assert!(desk.has("2026-12-29/NSE_FO_contract_28122026.csv.gz"));
    desk.at(MONDAY, 17, 20).await;
    assert_eq!(desk.times(CONTRACTS), 0);

    // a new start changes nothing
    desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
    desk.at(MONDAY, 17, 30).await;
    assert_eq!(desk.times(CONTRACTS), 0);
}

#[tokio::test]
async fn r24_not_published_yet_is_no_fault_until_the_file_is_late() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let check = desk.at(TUESDAY, 8, 20).await;
    assert_eq!(check.state, State::Waiting, "{check:?}");
    assert!(desk.downloads.logged.is_empty());
    let check = desk.at(TUESDAY, 8, 30).await;
    assert_eq!(check.state, State::Warning);
    let late = "late: Holidays (holidays-downloaded.json), Company actions (company-actions-downloaded.json), NSE F&O";
    assert!(check.detail.starts_with(late), "{check:?}");
    assert_eq!(check.detail.matches("6 more: the site does not give it (404)").count(), 1, "{check:?}");
    assert!(desk.downloads.logged.is_empty());
}

#[tokio::test]
async fn r24_the_same_fault_is_logged_once() {
    let mut desk = Desk::new(Segment::NseFo).await;
    desk.exchanges.publish_as(CONTRACTS, 503, "", "");
    for minute in [0, 10] {
        desk.at(MONDAY, 17, minute).await;
        let logged: Vec<_> = desk.downloads.logged.keys().cloned().collect();
        assert_eq!(logged, ["the site says 503"]);
    }
    let new = desk.downloads.log(&desk.downloads.missing(&desk.calendar, ist::at(MONDAY, 17, 10)).unwrap());
    assert_eq!(new, 0);
    desk.exchanges.publish(CONTRACTS, packed("x"));
    desk.at(MONDAY, 17, 20).await;
    assert!(desk.downloads.logged.is_empty());
}

#[tokio::test]
async fn r24_a_file_that_is_not_what_was_asked_for_is_not_kept() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let span = "nsearchives.nseindia.com/archives/nsccl/span/nsccl.20261229.i1.zip";
    desk.exchanges.publish(CONTRACTS, "not packed");
    desk.exchanges.publish(span, archive("nsccl.20261228.i01.spn"));
    desk.at(MONDAY, 18, 0).await;
    assert!(!desk.has("2026-12-29/NSE_FO_contract_28122026.csv.gz") && !desk.has("2026-12-29/nsccl.20261229.i1.zip"));
    let left = std::fs::read_dir(desk.folder.0.join("downloads/2026-12-29")).unwrap().count();
    assert_eq!(left, 0, "no half files");
    desk.exchanges.publish(span, archive("nsccl.20261229.i01.spn"));
    desk.at(MONDAY, 18, 10).await;
    assert!(desk.has("2026-12-29/nsccl.20261229.i1.zip"));
}

#[tokio::test]
async fn r24_contracts_of_bse_are_asked_for_until_the_ones_of_the_day_come() {
    let mut desk = Desk::new(Segment::BseCash).await;
    let place = "www.bseindia.com/downloads/Help/file/SCRIP.zip";
    let stored = desk.folder.0.join("downloads/2026-12-29/SCRIP.zip");
    let time = || std::fs::metadata(&stored).unwrap().modified().unwrap();
    desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_28122026.csv"));
    desk.at(TUESDAY, 6, 0).await;
    let first = time();
    std::thread::sleep(std::time::Duration::from_millis(20));
    desk.at(TUESDAY, 6, 10).await;
    assert_eq!((desk.times(place), time()), (2, first), "the same file again changes nothing");
    desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_29122026.csv"));
    desk.at(TUESDAY, 6, 20).await;
    assert!(time() > first);
    desk.at(TUESDAY, 6, 30).await;
    assert_eq!(desk.times(place), 1);
}

#[tokio::test]
async fn r27_what_a_person_has_placed_is_not_fetched() {
    let mut desk = Desk::new(Segment::NseFo).await;
    desk.write("by-hand/2026-12-29/NSE_FO_contract_28122026.csv", "x");
    desk.at(MONDAY, 17, 0).await;
    assert_eq!(desk.times(CONTRACTS), 0);
}

#[tokio::test]
async fn lists_come_once_a_day_and_keep_their_time_when_nothing_is_new() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.nseindia.com/api/holiday-master?type=trading";
    desk.exchanges.publish_as(place, 200, "application/json", "{}");
    desk.at(TUESDAY, 6, 0).await;
    assert!(!desk.has("holidays-downloaded.json"), "it is no list");
    let one = r#"[{"tradingDate":"25-Dec-2026","description":"x"}]"#;
    let list = format!(r#"{{"CM":{one},"FO":{one},"CD":{one},"COM":{one}}}"#);
    desk.exchanges.publish_as(place, 200, "application/json", list);
    desk.exchanges.heard();
    for (hour, asked) in [(7, 1), (12, 0)] {
        desk.at(TUESDAY, hour, 0).await;
        assert_eq!(desk.times(place), asked, "{hour}");
    }
    desk.at(date(2026, 12, 30), 6, 0).await;
    assert_eq!(desk.times(place), 1);
    assert!(desk.has("holidays-downloaded.json"));
}

#[tokio::test]
async fn files_for_members_need_a_login_and_without_one_nobody_is_asked() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let file = "F_AEL_OPT_CONTRACTS_29122026.csv";
    let place = format!(
        "www.connect2nse.com/extranet-api/common/file/download/2.0?segment=FO&folderPath=/Limit%20Files&filename={file}"
    );
    desk.exchanges.publish(&place, "x");
    let check = desk.at(MONDAY, 18, 0).await;
    assert!(check.detail.contains("no login for NSE's site for members, so its files are placed by hand"), "{check:?}");
    assert!(!desk.exchanges.heard().iter().any(|h| h.contains("extranet")));
    desk.write("nse", &nse_login());
    desk.at(MONDAY, 18, 1).await;
    assert!(desk.has(&format!("2026-12-29/{file}")));
    desk.write("nse", "member code = 1\n");
    let check = desk.at(MONDAY, 18, 2).await;
    assert_eq!(check.state, State::Failed);
    assert!(check.detail.contains("cannot be used: not filled in: login, password, key"), "{check:?}");
}

#[tokio::test]
async fn a_certificate_of_the_desk_that_cannot_be_used_is_named() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("own/page.crt", "<html>");
    let of = |name: &str| desk.folder.0.join(name);
    desk.write("roots", &desk.exchanges.root());
    let secured = Secured::new(&of("roots"), &of("own"), &of("kept")).unwrap();
    desk.downloads = Desk::downloads_with(secured, &desk.folder);
    // nothing trades, so nobody is asked
    let sunday = Calendar::new(Segment::ALL.map(|segment| {
        let (closure, occasion) = (Closure::Full, "x".into());
        Holiday { segment, date: MONDAY, closure, occasion }
    }));
    let check = desk.downloads.step(&sunday, ist::at(MONDAY, 5, 0)).await.unwrap();
    assert_eq!(check.state, State::Failed);
    let named = "certificate page.crt: there is no certificate in it, so it is not used";
    assert!(check.detail.contains(named), "{check:?}");
}

#[tokio::test]
async fn r25_a_wrong_login_is_tried_once_until_somebody_changes_it() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.connect2nse.com/extranet-api/login/2.0";
    desk.write("nse", &nse_login_with("other"));
    let check = desk.at(MONDAY, 18, 0).await;
    assert_eq!((desk.times(place), check.state), (1, State::Failed));
    assert!(check.detail.contains("it is not tried again until the login is changed"), "{check:?}");
    desk.at(MONDAY, 22, 0).await;
    assert_eq!(desk.times(place), 0);

    // a new start changes nothing, and what is remembered for it does not give the login away
    desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
    let check = desk.at(MONDAY, 22, 5).await;
    assert_eq!((desk.times(place), check.state), (0, State::Failed));
    assert!(check.detail.contains("it is not tried again until the login is changed"), "{check:?}");
    for entry in std::fs::read_dir(desk.folder.0.join("downloads")).unwrap() {
        let path = entry.unwrap().path();
        let text = if path.is_file() { std::fs::read_to_string(&path).unwrap() } else { String::new() };
        assert!(!text.contains("other"), "{path:?}: {text}");
    }
    // neither does a file that is empty for a moment
    desk.write("nse", "");
    desk.at(MONDAY, 22, 6).await;
    desk.write("nse", &nse_login_with("other"));
    desk.at(MONDAY, 22, 7).await;
    assert_eq!(desk.times(place), 0);

    desk.write("nse", &nse_login());
    let check = desk.at(MONDAY, 22, 10).await;
    assert_eq!(desk.times(place), 1);
    assert!(!check.detail.contains("refused"), "{check:?}");
}

#[tokio::test]
async fn r25_a_refused_sign_in_at_the_file_server_waits_ten_minutes() {
    // too many sessions, another number, and a server that only goes away
    for refusal in ["530 Too many sessions for this user.", "421 closing", ""] {
        let mut desk = Desk::new(Segment::Mcx).await;
        desk.exchanges.refuses_with(refusal);
        desk.write("mcx", &mcx_login_with("other"));
        for (minute, expected) in [(0, 1), (5, 0), (9, 0), (10, 1), (20, 0)] {
            desk.at(TUESDAY, 7, minute).await;
            assert_eq!(desk.times("USER desk"), expected, "{refusal} {minute}");
        }
        // the wait goes on over a new start
        desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
        for (minute, expected) in [(25, 0), (30, 1)] {
            desk.at(TUESDAY, 7, minute).await;
            assert_eq!(desk.times("USER desk"), expected, "{refusal} {minute}");
        }
    }
}

#[tokio::test]
async fn r25_a_login_that_the_file_server_calls_wrong_is_tried_once() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login_with("other"));
    for (minute, expected) in [(0, 1), (10, 0), (30, 0)] {
        let check = desk.at(TUESDAY, 7, minute).await;
        assert_eq!(desk.times("USER desk"), expected, "{minute}");
        assert!(check.detail.contains("it is not tried again until the login is changed"), "{check:?}");
    }
}

#[tokio::test]
async fn r25_a_site_that_is_down_has_refused_nobody_and_is_asked_every_ten_minutes() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.connect2nse.com/extranet-api/login/2.0";
    desk.exchanges.publish_as(place, 503, "text/html", "<html>");
    desk.write("nse", &nse_login());
    for minute in [0, 10, 20, 30] {
        let check = desk.at(MONDAY, 18, minute).await;
        assert_eq!(desk.times(place), 1, "{minute}");
        assert!(!check.detail.contains("refused"), "{check:?}");
    }
}

#[tokio::test]
async fn r24_a_site_that_never_answers_holds_up_no_other_one() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.calendar = Calendar::default();
    desk.write("mcx", &mcx_login());
    desk.exchanges.never_answers("nsearchives.nseindia.com");
    desk.downloads.patience = Duration::from_secs(1);
    let prices = "www.bseindia.com/download/BhavCopy/Equity/BhavCopy_BSE_CM_0_0_0_20261228_F_0000.CSV";
    for (minute, is_due) in [(30, true), (31, false), (35, true), (40, true)] {
        let step = tokio::time::timeout(Duration::from_secs(10), desk.at(MONDAY, 18, minute));
        let check = step.await.expect("nobody waits for it");
        let heard = desk.exchanges.heard();
        assert_eq!(heard.iter().any(|h| h == "NLST Common/RPFFile"), is_due, "{minute}: {heard:?}");
        if minute != 35 {
            assert_eq!(heard.iter().any(|h| h == prices), is_due, "{minute}: {heard:?}");
        }
        assert_eq!(check.state, State::Warning, "{check:?}");
    }
}

#[tokio::test]
async fn r24_a_file_of_mcx_that_cannot_be_used_keeps_no_other_one_away() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let edition = |name: &str| format!("MCXRPF-20261229-{name}.spn");
    for (name, content) in [("0930-01-i", "x"), ("1130-02-i", ""), ("1230-02-x", "x"), ("1330-03-i", "x")] {
        desk.exchanges.publish(&format!("Common/RPFFile/{}", edition(name)), content);
    }
    let check = desk.at(TUESDAY, 13, 40).await;
    assert!(desk.has(&format!("2026-12-29/{}", edition("1330-03-i"))));
    let named = "MCXRPF-20261229-1130-02-i.spn: it is empty";
    assert!(check.detail.contains(named), "{check:?}");
    desk.exchanges.publish(&format!("Common/RPFFile/{}", edition("1130-02-i")), "x");
    desk.at(TUESDAY, 13, 45).await;
    assert!(desk.has(&format!("2026-12-29/{}", edition("1130-02-i"))));
}

#[tokio::test]
async fn r24_after_a_break_at_the_file_server_the_others_wait_their_time_and_come_first_then() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let contracts = "Common/Contract Master/CTCLContractMaster/MCXScrips.bcp";
    let prices = "Common/Bhavcopy_MCX_CO_0_0_0_20261225_F_0000.csv";
    desk.exchanges.publish(contracts, vec![7; 1000]);
    desk.exchanges.breaks_off(contracts);
    desk.calendar = Calendar::default();
    for (minute, sign_ins, asked) in [(0, 1, contracts), (1, 0, ""), (4, 0, ""), (10, 1, prices)] {
        desk.at(MONDAY, 7, minute).await;
        let heard = desk.exchanges.heard();
        assert_eq!(heard.iter().filter(|h| *h == "USER desk").count(), sign_ins, "{minute}: {heard:?}");
        let first = heard.iter().find_map(|h| h.strip_prefix("RETR ")).unwrap_or_default();
        assert_eq!(first, asked, "{minute}");
    }
}

#[tokio::test]
async fn r24_the_page_names_the_newest_edition_of_mcx_because_nobody_knows_when_the_next_is_due() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    desk.exchanges.publish("Common/RPFFile/MCXRPF-20261229-0930-01-i.spn", "x");
    for (hour, minute) in [(9, 40), (18, 0)] {
        let check = desk.at(TUESDAY, hour, minute).await;
        assert!(check.detail.contains("the newest MCX SPAN is MCXRPF-20261229-0930-01-i.spn"), "{check:?}");
    }
}

#[tokio::test]
async fn r24_every_edition_of_mcx_comes_as_soon_as_it_is_out_and_only_once() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let edition = |name: &str| format!("Common/RPFFile/MCXRPF-20261229-{name}-i.spn");
    desk.exchanges.publish(&edition("0930-01"), "x");
    desk.at(TUESDAY, 9, 40).await;
    desk.exchanges.publish(&edition("1130-02"), "x");
    desk.exchanges.heard();
    let start = ist::at(TUESDAY, 11, 40);
    desk.downloads.step(&desk.calendar, start).await.unwrap();
    let heard = desk.exchanges.heard();
    assert!(heard.contains(&format!("RETR {}", edition("1130-02"))), "{heard:?}");
    assert!(!heard.contains(&format!("RETR {}", edition("0930-01"))), "{heard:?}");
    desk.downloads.step(&desk.calendar, start + SignedDuration::from_mins(5)).await.unwrap();
    assert!(!desk.exchanges.heard().iter().any(|h| h.contains("RETR Common/RPFFile")));
    assert!(desk.has("2026-12-29/MCXRPF-20261229-0930-01-i.spn"));
}
