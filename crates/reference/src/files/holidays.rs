//! NSE's holiday list, which also covers BSE and MCX. It is JSON: a list of holidays for each market.

use kernel::Segment;
use serde_json::Value;

use super::table::date;
use super::{FileProblem, Lines, Refusal, bad};
use crate::domain::calendar::{Closure, Holiday};

/// The markets in the list that we trade in. BSE keeps the same holidays as NSE.
const MARKETS: [(&str, &[Segment]); 4] = [
    ("CM", &[Segment::NseCash, Segment::BseCash]),
    ("FO", &[Segment::NseFo, Segment::BseFo]),
    ("CD", &[Segment::NseCurrency]),
    ("COM", &[Segment::Mcx]),
];

/// One entry of the list gives a holiday for every segment of its market.
pub fn holidays(bytes: &[u8]) -> Result<Lines<Vec<Holiday>>, FileProblem> {
    let root: Value = serde_json::from_slice(bytes).map_err(|_| FileProblem::Unreadable("it is not JSON".into()))?;
    let mut out = Lines::default();
    let mut place = 0;
    for (market, segments) in MARKETS {
        let entries = root.get(market).and_then(Value::as_array);
        let entries = entries.ok_or_else(|| FileProblem::NoColumn(format!("{market} (a list of holidays)")))?;
        for entry in entries {
            place += 1;
            out.add(place, holiday(entry, segments));
        }
    }
    out.refuse_repeats("the date stands twice for one market", |days: &Vec<Holiday>| {
        days.first().map(|h| (h.segment, h.date))
    });
    Ok(out)
}

fn holiday(entry: &Value, segments: &[Segment]) -> Result<Vec<Holiday>, Refusal> {
    let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::trim);
    let Some(date) = text("tradingDate").and_then(date) else { return bad("the date is missing or not a date") };
    let is_open = |key: &str| match text(key) {
        None => Ok(None),
        Some(s) if s.eq_ignore_ascii_case("open") => Ok(Some(true)),
        Some(s) if s.eq_ignore_ascii_case("closed") => Ok(Some(false)),
        Some(_) => bad("a session is neither open nor closed"),
    };
    let closure = match (is_open("morning_session")?, is_open("evening_session")?) {
        // markets with one session say nothing about sessions
        (None | Some(false), None | Some(false)) => Closure::Full,
        (Some(false) | None, Some(true)) => Closure::Morning,
        (Some(true), Some(false) | None) => Closure::Evening,
        (Some(true), Some(true)) => return Err(Refusal::LeftOut("open in both sessions".into())),
    };
    let occasion = text("description").unwrap_or("holiday").to_string();
    Ok(segments.iter().map(|&segment| Holiday { segment, date, closure, occasion: occasion.clone() }).collect())
}

#[cfg(test)]
mod tests {
    use jiff::civil::date as day;

    use super::*;

    #[test]
    fn a_holiday_counts_for_the_segments_of_its_market_and_can_close_one_session() {
        let text = r#"{
            "CM": [{"tradingDate":"26-Jan-2026","description":"Republic Day","morning_session":null,"evening_session":null}],
            "FO": [], "CD": [], "NDM": [{"tradingDate":"x"}],
            "COM": [
                {"tradingDate":"26-Jan-2026","description":"Republic Day","morning_session":"Closed","evening_session":"Closed"},
                {"tradingDate":"03-Mar-2026","description":"Holi","morning_session":"Closed","evening_session":"Open"},
                {"tradingDate":"01-Jan-2026","description":"New Year","morning_session":"Open","evening_session":"Closed"},
                {"tradingDate":"08-Nov-2026","description":"Diwali","morning_session":"Open","evening_session":"Open"},
                {"tradingDate":"soon"}
            ]
        }"#;
        let lines = holidays(text.as_bytes()).unwrap();
        let found: Vec<_> = lines.good.iter().flatten().map(|h| (h.segment, h.date, h.closure)).collect();
        assert_eq!(
            found,
            [
                (Segment::NseCash, day(2026, 1, 26), Closure::Full),
                (Segment::BseCash, day(2026, 1, 26), Closure::Full),
                (Segment::Mcx, day(2026, 1, 26), Closure::Full),
                (Segment::Mcx, day(2026, 3, 3), Closure::Morning),
                (Segment::Mcx, day(2026, 1, 1), Closure::Evening),
            ]
        );
        assert_eq!((lines.left_out.total(), lines.bad.total()), (1, 1));
    }

    #[test]
    fn a_list_without_one_of_our_markets_is_not_read() {
        assert!(holidays(br#"{"CM":[],"FO":[],"CD":[]}"#).is_err());
        assert!(holidays(b"<html>").is_err());
    }
}
