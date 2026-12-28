//! Splits the broker's file into lines and fields.

use csv::{ReaderBuilder, StringRecord, Trim};
use reference::files::{self, FileProblem, Lines, Refusal};

use crate::domain::broker_file::{BrokerLine, Layout};

pub fn read(bytes: &[u8], layout: &Layout) -> Result<Lines<BrokerLine>, FileProblem> {
    let text = files::text(bytes);
    if text.trim().is_empty() {
        return Err(FileProblem::Empty);
    }
    let separator = u8::try_from(layout.separator)
        .map_err(|_| FileProblem::Unreadable(format!("fields cannot be separated by {:?}", layout.separator)))?;
    let mut reader = ReaderBuilder::new()
        .delimiter(separator)
        .has_headers(false)
        .flexible(true)
        .trim(Trim::All)
        .from_reader(text.as_bytes());
    let mut out = Lines::default();
    let mut record = StringRecord::new();
    loop {
        let line = reader.position().line();
        match reader.read_record(&mut record) {
            Ok(false) => return Ok(out),
            Ok(true) => {
                let line = record.position().map_or(line, csv::Position::line);
                let is_empty = record.iter().all(str::is_empty);
                if line > layout.header_lines as u64 && !is_empty {
                    let fields: Vec<&str> = record.iter().collect();
                    out.add(line, layout.line(line, &fields).map_err(Refusal::Bad));
                }
            }
            Err(_) => out.add(line, Err(Refusal::Bad("the line is not in the CSV format".into()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::broker_file::tests::SETTINGS;

    #[test]
    fn every_line_is_a_position_or_cannot_be_read() {
        let layout = Layout::read(&format!("{SETTINGS}\nheader lines = 1")).unwrap();
        let text = b"Client,Symbol\r\nC1,ACME\xa0,EQ,,,,\"1,000\",5,,\r\n,,,,,,,,,\r\nC2\r\nC3,ACME,EQ,,,,,,1,5";
        let lines = read(text, &layout).unwrap();
        let found: Vec<_> = lines.good.iter().map(|l| (l.number, l.client.as_str(), l.contract.symbol())).collect();
        assert_eq!(found, [(2, "C1", "ACME"), (5, "C3", "ACME")]);
        assert_eq!(lines.good[0].quantity, rust_decimal::dec!(1000));
        assert_eq!(lines.bad.total(), 1);
        assert_eq!(read(b" \n", &layout), Err(FileProblem::Empty));
    }
}
