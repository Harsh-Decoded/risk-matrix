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
    verdicts: Vec<Verdict>,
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
        Self { exchanges, folder, downloads, calendar, verdicts: vec![] }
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
        self.downloads.step(&self.calendar, &self.verdicts, ist::at(day, hour, minute)).await.unwrap()
    }

    /// The load has looked at the newest file of this name, which is one of Tuesday or a list.
    fn says(&mut self, name: &str, said: Said) {
        // some clocks of files go a little slow
        std::thread::sleep(Duration::from_millis(20));
        let folders = ["by-hand/2026-12-29", "downloads/2026-12-29", "downloads"].map(|f| self.folder.0.join(f));
        let found = folders.iter().flat_map(|folder| folder::list(folder, &recognise).unwrap());
        let newest = found.filter(|f| f.name == name).max_by_key(|f| f.modified).unwrap();
        let hash = folder::hash(&newest.read().unwrap());
        self.verdicts.retain(|v| v.file_name != name || v.hash != hash);
        self.verdicts.push(Verdict { day: TUESDAY, file_name: name.into(), hash, said, at: Timestamp::now() });
        std::thread::sleep(Duration::from_millis(20));
    }

    fn has(&self, name: &str) -> bool {
        self.folder.0.join("downloads").join(name).exists()
    }

    fn times(&self, address: &str) -> usize {
        self.exchanges.heard().iter().filter(|h| *h == address).count()
    }

    fn write(&self, name: &str, text: &str) {
        self.place(name, text.as_bytes());
    }

    fn place(&self, name: &str, content: &[u8]) {
        let path = self.folder.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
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
    let new = desk.downloads.log(&desk.downloads.missing(&desk.calendar, &[], ist::at(MONDAY, 17, 10)).unwrap());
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
async fn r24_contracts_of_bse_that_come_late_in_the_morning_are_fetched_too() {
    let mut desk = Desk::new(Segment::BseCash).await;
    let place = "www.bseindia.com/downloads/Help/file/SCRIP.zip";
    let file = "BSE_EQ_SCRIP_28122026.csv in SCRIP.zip";
    desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_28122026.csv"));
    desk.at(TUESDAY, 8, 0).await;

    // Monday has traded with the same file
    desk.says(file, Said::Old);
    let check = desk.at(TUESDAY, 8, 20).await;
    assert_eq!((desk.times(place), check.state), (2, State::Warning));
    let late = format!("BSE cash contracts (SCRIP.zip): {file} is the same as on an earlier day");
    assert!(check.detail.contains(&late), "{check:?}");

    // it is new, so BSE can have made it for Tuesday
    desk.says(file, Said::New);
    let check = desk.at(TUESDAY, 9, 0).await;
    assert_eq!(desk.times(place), 1);
    let in_use = format!("in use until a newer one comes: BSE cash contracts ({file})");
    assert!(check.detail.contains(&in_use) && !check.detail.contains("SCRIP.zip):"), "{check:?}");

    desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_29122026.csv"));
    let check = desk.at(TUESDAY, 9, 10).await;
    assert_eq!(desk.times(place), 1);
    assert!(!check.detail.contains("SCRIP"), "{check:?}");
    desk.at(TUESDAY, 9, 20).await;
    assert_eq!(desk.times(place), 0);
}

#[tokio::test]
async fn r24_contracts_of_bse_that_nobody_can_place_are_named_until_somebody_places_them_by_hand() {
    let mut desk = Desk::new(Segment::BseCash).await;
    let (name, of_monday) = ("BSE_EQ_SCRIP_28122026.csv in SCRIP.zip", archive("BSE_EQ_SCRIP_28122026.csv"));
    desk.exchanges.publish("www.bseindia.com/downloads/Help/file/SCRIP.zip", of_monday.clone());
    desk.at(TUESDAY, 8, 0).await;
    desk.says(name, Said::Unsure);
    let check = desk.at(TUESDAY, 8, 20).await;
    assert_eq!(check.state, State::Warning);
    assert!(check.detail.contains(&format!("nobody can tell whether {name} is of this day")), "{check:?}");
    // the load finds nothing new in it and says nothing about it
    desk.place("by-hand/2026-12-29/SCRIP.zip", &of_monday);
    let check = desk.at(TUESDAY, 8, 25).await;
    let in_use = format!("in use until a newer one comes: BSE cash contracts ({name})");
    assert!(check.detail.contains(&in_use) && !check.detail.contains("nobody"), "{check:?}");
}

/// In the evening BSE puts the file for the next day in the place of the last one, and it carries the date of today.
#[tokio::test]
async fn r24_contracts_that_come_after_the_close_are_not_taken_for_the_day_that_is_over() {
    let mut desk = Desk::new(Segment::BseCash).await;
    let place = "www.bseindia.com/downloads/Help/file/SCRIP.zip";
    let stored = desk.folder.0.join("downloads/2026-12-29/SCRIP.zip");
    let of_today = archive("BSE_EQ_SCRIP_28122026.csv");
    desk.exchanges.publish(place, of_today.clone());
    desk.at(TUESDAY, 6, 0).await;
    desk.says("BSE_EQ_SCRIP_28122026.csv in SCRIP.zip", Said::New);
    desk.at(TUESDAY, 15, 29).await;
    assert_eq!(desk.times(place), 2, "until the close it can be replaced");
    desk.exchanges.publish(place, archive("BSE_EQ_SCRIP_29122026.csv"));
    for (hour, minute) in [(15, 39), (18, 30), (23, 50)] {
        let check = desk.at(TUESDAY, hour, minute).await;
        assert_eq!(desk.times(place), 0, "{hour}:{minute}");
        assert!(!check.detail.contains("SCRIP.zip"), "{check:?}");
        assert_eq!(std::fs::read(&stored).unwrap(), of_today);
    }
    // on the next morning it is the right one
    desk.at(date(2026, 12, 30), 6, 0).await;
    assert!(desk.has("2026-12-30/SCRIP.zip"));
}

#[tokio::test]
async fn r24_contracts_of_mcx_are_asked_for_until_they_are_not_those_of_the_day_before() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let (file, place) = ("MCXScrips.bcp", "Common/Contract Master/CTCLContractMaster/MCXScrips.bcp");
    let retrieved = |desk: &Desk| desk.times(&format!("RETR {place}"));
    desk.exchanges.publish(place, "of Monday");
    desk.at(TUESDAY, 7, 0).await;
    desk.says(file, Said::Old);
    let check = desk.at(TUESDAY, 8, 40).await;
    assert_eq!((retrieved(&desk), check.state), (2, State::Warning));
    let late = "MCX contracts (MCXScrips.bcp): MCXScrips.bcp is the same as on an earlier day";
    assert!(check.detail.contains(late), "{check:?}");

    desk.exchanges.publish(place, "of Tuesday");
    let check = desk.at(TUESDAY, 8, 50).await;
    assert_eq!(retrieved(&desk), 1);
    assert!(check.detail.contains("MCX contracts (MCXScrips.bcp): the load has not looked at it yet"), "{check:?}");
    desk.says(file, Said::New);
    let check = desk.at(TUESDAY, 9, 0).await;
    assert_eq!(retrieved(&desk), 0);
    assert!(!check.detail.contains("MCXScrips"), "{check:?}");
}

/// The load can compare it only with the last file that it has seen of the day before, which may not have been the last one
/// of that day.
#[tokio::test]
async fn r24_contracts_of_mcx_are_asked_for_until_they_are_due_whatever_the_load_says() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let (file, place) = ("MCXScrips.bcp", "Common/Contract Master/CTCLContractMaster/MCXScrips.bcp");
    let stored = |desk: &Desk| std::fs::read(desk.folder.0.join("downloads/2026-12-29").join(file)).unwrap();
    desk.exchanges.publish(place, "the last one of Monday");
    desk.at(TUESDAY, 7, 0).await;
    desk.says(file, Said::New);
    desk.exchanges.publish(place, "of Tuesday");
    desk.at(TUESDAY, 8, 0).await;
    assert_eq!(stored(&desk), b"of Tuesday");
    desk.says(file, Said::New);
    desk.exchanges.heard();
    desk.at(TUESDAY, 8, 30).await;
    assert_eq!(desk.times(&format!("RETR {place}")), 0);
}

#[tokio::test]
async fn r24_contracts_that_nobody_can_tell_from_those_of_the_day_before_are_asked_for_and_named() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let (file, place) = ("MCXScrips.bcp", "Common/Contract Master/CTCLContractMaster/MCXScrips.bcp");
    desk.exchanges.publish(place, "x");
    desk.at(TUESDAY, 7, 0).await;
    desk.says(file, Said::Unsure);
    for hour in [9, 14, 23] {
        desk.exchanges.heard();
        let check = desk.at(TUESDAY, hour, 0).await;
        assert_eq!((desk.times(&format!("RETR {place}")), check.state), (1, State::Warning), "{hour}");
        let named = "MCX contracts (MCXScrips.bcp): nobody can tell whether MCXScrips.bcp is of this day, because there is \
                     none of the trading day before";
        assert!(check.detail.contains(named), "{check:?}");
    }
    // somebody has looked at it, and has put it there
    desk.write(&format!("by-hand/2026-12-29/{file}"), "x");
    let check = desk.at(TUESDAY, 23, 10).await;
    assert!(!check.detail.contains(file), "{check:?}");
}

#[tokio::test]
async fn r24_a_good_file_does_not_count_as_refused_because_of_another_one_of_its_name() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let name = "NSE_FO_contract_28122026.csv.gz";
    let by_hand = format!("by-hand/2026-12-29/{name}");
    desk.exchanges.publish(CONTRACTS, packed("x"));
    desk.at(MONDAY, 17, 0).await;
    desk.says(name, Said::New);
    desk.place(&by_hand, &packed("<html>"));
    desk.says(name, Said::Refused);
    desk.exchanges.heard();
    for is_there in [true, false] {
        if !is_there {
            std::fs::remove_file(desk.folder.0.join(&by_hand)).unwrap();
        }
        let check = desk.at(MONDAY, 17, 10).await;
        assert_eq!(desk.times(CONTRACTS), 0, "{is_there}");
        assert!(!check.detail.contains("refused"), "{is_there} {check:?}");
    }
}

#[tokio::test]
async fn r24_a_list_that_the_load_has_refused_is_asked_for_again_and_named() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.nseindia.com/api/holiday-master?type=trading";
    let list = |days: &[&str]| {
        let days: Vec<_> = days.iter().map(|d| format!(r#"{{"tradingDate":"{d}-2026","description":"x"}}"#)).collect();
        let one = days.join(",");
        format!(r#"{{"CM":[{one}],"FO":[{one}],"CD":[{one}],"COM":[{one}]}}"#)
    };
    desk.exchanges.publish_as(place, 200, "application/json", list(&["25-Dec"]));
    desk.at(TUESDAY, 6, 0).await;
    desk.says("holidays-downloaded.json", Said::Refused);
    for minute in [10, 20] {
        desk.exchanges.heard();
        let check = desk.at(TUESDAY, 6, minute).await;
        assert_eq!((desk.times(place), check.state), (1, State::Warning), "{minute}");
        let named = "refused by the load, and asked for again: Holidays (holidays-downloaded.json)";
        assert!(check.detail.contains(named), "{check:?}");
    }
    desk.exchanges.publish_as(place, 200, "application/json", list(&["01-May", "25-Dec"]));
    let check = desk.at(TUESDAY, 6, 30).await;
    assert!(!check.detail.contains("refused"), "{check:?}");
    desk.exchanges.heard();
    desk.at(TUESDAY, 6, 40).await;
    assert_eq!(desk.times(place), 0);
}

#[tokio::test]
async fn r24_a_file_that_the_load_has_refused_is_asked_for_again_and_named() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let name = "NSE_FO_contract_28122026.csv.gz";
    desk.exchanges.publish(CONTRACTS, packed("x"));
    desk.at(MONDAY, 17, 0).await;
    desk.says(name, Said::Refused);
    let check = desk.at(MONDAY, 17, 5).await;
    assert_eq!((desk.times(CONTRACTS), check.state), (1, State::Warning), "asked for once until now");
    let named = format!("refused by the load, and asked for again: NSE F&O contracts ({name})");
    assert!(check.detail.contains(&named), "{check:?}");

    // the site still has the same one, which stays as it is, or the load would refuse it again and again
    let time = |desk: &Desk| {
        let path = desk.folder.0.join("downloads/2026-12-29").join(name);
        std::fs::metadata(path).unwrap().modified().unwrap()
    };
    let first = time(&desk);
    let check = desk.at(MONDAY, 17, 10).await;
    assert_eq!((desk.times(CONTRACTS), time(&desk)), (1, first));
    assert!(check.detail.contains(&named), "{check:?}");

    desk.exchanges.publish(CONTRACTS, packed("the right one"));
    let check = desk.at(MONDAY, 17, 20).await;
    assert_eq!(desk.times(CONTRACTS), 1);
    assert!(!check.detail.contains("refused"), "{check:?}");
    desk.at(MONDAY, 17, 30).await;
    assert_eq!(desk.times(CONTRACTS), 0);
}

#[tokio::test]
async fn r24_an_edition_of_mcx_that_was_only_half_there_comes_again() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let name = "MCXRPF-20261229-0930-01-i.spn";
    let place = format!("Common/RPFFile/{name}");
    desk.exchanges.publish(&place, "<spanFile><a>");
    desk.at(TUESDAY, 9, 35).await;
    desk.says(name, Said::Refused);
    let check = desk.at(TUESDAY, 9, 36).await;
    assert_eq!(check.state, State::Warning);
    assert!(
        check.detail.contains(&format!("refused by the load, and asked for again: MCX SPAN ({name})")),
        "{check:?}"
    );
    desk.exchanges.publish(&place, "<spanFile><a></a></spanFile>");
    desk.exchanges.heard();
    let check = desk.at(TUESDAY, 9, 40).await;
    assert_eq!(desk.times(&format!("RETR {place}")), 1);
    let stored = desk.folder.0.join("downloads/2026-12-29").join(name);
    assert_eq!(std::fs::read_to_string(stored).unwrap(), "<spanFile><a></a></spanFile>");
    assert!(!check.detail.contains("refused by the load"), "{check:?}");
}

#[tokio::test]
async fn r27_what_a_person_has_placed_is_not_fetched() {
    let mut desk = Desk::new(Segment::NseFo).await;
    desk.write("by-hand/2026-12-29/NSE_FO_contract_28122026.csv", "x");
    desk.at(MONDAY, 17, 0).await;
    assert_eq!(desk.times(CONTRACTS), 0);

    // except when it is of no use
    desk.says("NSE_FO_contract_28122026.csv", Said::Refused);
    desk.exchanges.publish(CONTRACTS, packed("x"));
    desk.at(MONDAY, 17, 10).await;
    assert!(desk.has("2026-12-29/NSE_FO_contract_28122026.csv.gz"));
}

#[tokio::test]
async fn r27_an_edition_of_mcx_that_a_person_has_placed_is_not_fetched() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let edition = |name: &str| format!("MCXRPF-20261229-{name}-i.spn");
    for name in ["0930-01", "1130-02"] {
        desk.exchanges.publish(&format!("Common/RPFFile/{}", edition(name)), "x");
    }
    desk.write(&format!("by-hand/2026-12-29/{}", edition("0930-01")), "x");
    desk.at(TUESDAY, 11, 40).await;
    assert!(!desk.has(&format!("2026-12-29/{}", edition("0930-01"))));
    assert!(desk.has(&format!("2026-12-29/{}", edition("1130-02"))));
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
    let check = desk.downloads.step(&sunday, &[], ist::at(MONDAY, 5, 0)).await.unwrap();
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

/// Somebody who saves the file again says that the login is right after all, also when nothing in it is new.
#[tokio::test]
async fn r25_a_login_that_was_saved_again_gets_one_try_at_the_next_start() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.connect2nse.com/extranet-api/login/2.0";
    desk.write("nse", &nse_login_with("other"));
    desk.at(MONDAY, 18, 0).await;
    std::thread::sleep(Duration::from_millis(20));
    desk.write("nse", &nse_login_with("other"));
    desk.exchanges.heard();
    // the running program sees the new time of the file
    desk.at(MONDAY, 18, 1).await;
    assert_eq!(desk.times(place), 0);
    for (minute, expected) in [(2, 1), (3, 0)] {
        desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
        desk.at(MONDAY, 18, minute).await;
        assert_eq!(desk.times(place), expected, "start at 18:0{minute}");
    }
}

#[tokio::test]
async fn r25_a_refused_sign_in_is_remembered_also_when_the_program_ends_while_another_site_is_silent() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.connect2nse.com/extranet-api/login/2.0";
    desk.exchanges.never_answers("nsearchives.nseindia.com");
    desk.write("nse", &nse_login_with("other"));
    for expected in [1, 0] {
        let step = tokio::time::timeout(Duration::from_secs(2), desk.at(MONDAY, 18, 0)).await;
        assert!(step.is_err(), "it waits for the other site");
        assert_eq!(desk.times(place), expected);
        desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
    }
}

#[tokio::test]
async fn r25_a_refused_sign_in_that_cannot_be_written_down_is_written_down_later() {
    let mut desk = Desk::new(Segment::NseFo).await;
    let place = "www.connect2nse.com/extranet-api/login/2.0";
    desk.write("nse", &nse_login_with("other"));
    let in_the_way = desk.folder.0.join("downloads/.refused-nse.part");
    std::fs::create_dir_all(&in_the_way).unwrap();
    desk.at(MONDAY, 18, 0).await;
    std::fs::remove_dir(&in_the_way).unwrap();
    desk.at(MONDAY, 18, 1).await;
    desk.exchanges.heard();
    desk.downloads = Desk::downloads(&desk.exchanges, &desk.folder);
    desk.at(MONDAY, 18, 2).await;
    assert_eq!(desk.times(place), 0);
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
async fn r25_a_file_server_that_wants_no_password_has_refused_no_login() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    desk.exchanges.is_closed_with(Some("530 Down for maintenance until 08:20."));
    for hour in [6, 7, 8] {
        let check = desk.at(TUESDAY, hour, 10).await;
        assert_eq!((desk.times("USER desk"), check.state), (1, State::Waiting), "{hour}");
        assert!(check.detail.contains("the server says 530 Down for maintenance until 08:20"), "{check:?}");
    }
    desk.exchanges.is_closed_with(None);
    desk.exchanges.publish("Common/Contract Master/CTCLContractMaster/MCXScrips.bcp", "x");
    desk.at(TUESDAY, 8, 20).await;
    assert!(desk.has("2026-12-29/MCXScrips.bcp"));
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
    desk.write("nse", &nse_login());
    // the last ones come from what stands before the site, and it has looked at no login either
    for (hour, status) in [(18, 503), (19, 403), (20, 429), (21, 404)] {
        desk.exchanges.publish_as(place, status, "text/html", "<html>");
        for minute in [0, 10, 20, 30] {
            let check = desk.at(MONDAY, hour, minute).await;
            assert_eq!(desk.times(place), 1, "{status} {minute}");
            assert!(!check.detail.contains("refused"), "{check:?}");
        }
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
async fn r24_editions_of_mcx_at_which_the_connection_breaks_every_time_keep_no_later_one_away() {
    let mut desk = Desk::new(Segment::Mcx).await;
    desk.write("mcx", &mcx_login());
    let edition = |name: &str| format!("MCXRPF-20261229-{name}-i.spn");
    for name in ["0930-01", "1130-02", "1230-03", "1330-04", "1430-05"] {
        desk.exchanges.publish(&format!("Common/RPFFile/{}", edition(name)), vec![7; 1000]);
    }
    for name in ["1130-02", "1230-03"] {
        desk.exchanges.breaks_off(&format!("Common/RPFFile/{}", edition(name)));
    }
    for minute in [40, 45, 50] {
        let check = desk.at(TUESDAY, 14, minute).await;
        assert_eq!(check.state, State::Warning, "{check:?}");
        assert!(check.detail.contains("-i.spn: files.example: the server says 426 connection closed"), "{check:?}");
    }
    for name in ["0930-01", "1330-04", "1430-05"] {
        assert!(desk.has(&format!("2026-12-29/{}", edition(name))), "{name}");
    }
    // each of the two has its turn again
    desk.exchanges.heard();
    for minute in [55, 59] {
        desk.at(TUESDAY, 14, minute).await;
    }
    desk.at(TUESDAY, 15, 0).await;
    let heard = desk.exchanges.heard();
    for name in ["1130-02", "1230-03"] {
        assert!(heard.contains(&format!("RETR Common/RPFFile/{}", edition(name))), "{heard:?}");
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
    desk.downloads.step(&desk.calendar, &[], start).await.unwrap();
    let heard = desk.exchanges.heard();
    assert!(heard.contains(&format!("RETR {}", edition("1130-02"))), "{heard:?}");
    assert!(!heard.contains(&format!("RETR {}", edition("0930-01"))), "{heard:?}");
    desk.downloads.step(&desk.calendar, &[], start + SignedDuration::from_mins(5)).await.unwrap();
    assert!(!desk.exchanges.heard().iter().any(|h| h.contains("RETR Common/RPFFile")));
    assert!(desk.has("2026-12-29/MCXRPF-20261229-0930-01-i.spn"));
}
