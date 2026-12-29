//! NSE's list of company actions: the CSV file that a person gets from its website, or the JSON that a program gets.

use jiff::civil::Date;
use serde_json::Value;

use super::table::{Table, date, decimal};
use super::{FileProblem, Lines, Refusal, bad};
use crate::domain::company_action::CompanyAction;

/// Every line with a date gives one, whether it matters or not, because the dates say which time the list covers.
pub fn company_actions(bytes: &[u8]) -> Result<Lines<CompanyAction>, FileProblem> {
    let is_json = bytes.iter().find(|b| !b.is_ascii_whitespace()).is_some_and(|b| *b == b'[');
    let mut lines = if is_json { from_json(bytes)? } else { from_csv(bytes)? };
    // a company with several series has a line for each
    let mut seen = std::collections::HashSet::new();
    lines.check(|a| {
        let is_new = seen.insert((a.ex_date, a.symbol.clone(), a.purpose.to_uppercase()));
        (!is_new).then(|| Refusal::LeftOut("the same action of another series".into()))
    });
    Ok(lines)
}

fn from_csv(bytes: &[u8]) -> Result<Lines<CompanyAction>, FileProblem> {
    let t = Table::named(bytes)?;
    let (symbol, purpose, ex_date) = (t.column("SYMBOL")?, t.column("PURPOSE")?, t.column("EX-DATE")?);
    let face_value = t.optional("FACE VALUE");
    Ok(t.read(|row| action(row.text(symbol), row.text(purpose), row.text(ex_date), row.text(face_value))))
}

fn from_json(bytes: &[u8]) -> Result<Lines<CompanyAction>, FileProblem> {
    let root: Value = serde_json::from_slice(bytes).map_err(|_| FileProblem::Unreadable("it is not JSON".into()))?;
    let mut out = Lines::default();
    for (entry, place) in root.as_array().into_iter().flatten().zip(1..) {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::trim).filter(|t| !t.is_empty());
        out.add(place, action(text("symbol"), text("subject"), text("exDate"), text("faceVal")));
    }
    Ok(out)
}

fn action(
    symbol: Option<&str>,
    purpose: Option<&str>,
    ex_date: Option<&str>,
    face_value: Option<&str>,
) -> Result<CompanyAction, Refusal> {
    let Some(symbol) = symbol.map(str::to_uppercase) else { return bad("the symbol is missing") };
    let Some(purpose) = purpose.map(String::from) else { return bad("the purpose is missing") };
    let ex_date: Date = match ex_date {
        None | Some("-") => return Err(Refusal::LeftOut("no ex-date is set yet".into())),
        Some(text) => date(text).ok_or_else(|| Refusal::Bad("the ex-date is not a date".into()))?,
    };
    let face_value = face_value.and_then(decimal).filter(|v| *v > rust_decimal::Decimal::ZERO);
    Ok(CompanyAction { ex_date, symbol, purpose, face_value })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date as day;
    use rust_decimal::dec;

    use super::*;

    #[test]
    fn the_file_and_the_answer_to_a_program_say_the_same() {
        let csv = "\u{feff}\"SYMBOL\",\"COMPANY NAME\",\"SERIES\",\"PURPOSE\",\"FACE VALUE\",\"EX-DATE\",\"RECORD DATE\"\n\
            \"ACME\",\"Acme Ltd\",\"EQ\",\"Bonus 1:1\",\"10\",\"29-Dec-2026\",\"29-Dec-2026\"\n\
            \"ACME\",\"Acme Ltd\",\"BE\",\"Bonus 1:1\",\"10\",\"29-Dec-2026\",\"29-Dec-2026\"\n\
            \"OTHER\",\"Other Ltd\",\"EQ\",\"Dividend - Rs 2 Per Share\",\"2\",\"soon\",\"-\"\n\
            \"OTHER\",\"Other Ltd\",\"EQ\",\"Dividend - Rs 2 Per Share\",\"2\",\"-\",\"-\"\n";
        let lines = company_actions(csv.as_bytes()).unwrap();
        let wanted = CompanyAction {
            ex_date: day(2026, 12, 29),
            symbol: "ACME".into(),
            purpose: "Bonus 1:1".into(),
            face_value: Some(dec!(10)),
        };
        assert_eq!((&lines.good[..], lines.left_out.total(), lines.bad.total()), (&[wanted.clone()][..], 2, 1));

        let json = r#" [{"symbol":"ACME","series":"EQ","subject":"Bonus 1:1","faceVal":"10","exDate":"29-Dec-2026",
            "recDate":"29-Dec-2026","comp":"Acme Limited","isin":null}]"#;
        assert_eq!(company_actions(json.as_bytes()).unwrap().good, [wanted]);
    }

    #[test]
    fn a_page_in_the_place_of_the_list_is_not_read() {
        assert!(company_actions(b"<html><body>Access denied</body></html>").is_err());
        assert!(company_actions(b"[1, 2").is_err());
    }
}
