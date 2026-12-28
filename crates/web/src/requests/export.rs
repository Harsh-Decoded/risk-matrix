//! A table as a file for Excel. The screen sends the rows it shows, so nobody can export what they cannot see.

use access::{Action, Entry};
use axum::extract::State;
use axum::http::header::{CONTENT_DISPOSITION, CONTENT_TYPE};
use axum::response::{IntoResponse, Response};
use rust_xlsxwriter::{Format, Workbook, XlsxError};
use serde::Deserialize;
use serde_json::json;

use super::{Sent, Web};
use crate::guard::Asker;
use crate::problem::Problem;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum FileKind {
    Csv,
    Xlsx,
}

#[derive(Deserialize)]
pub struct Export {
    format: FileKind,
    /// Without the ending.
    filename: String,
    #[serde(flatten)]
    table: Table,
}

#[derive(Deserialize)]
struct Table {
    columns: Vec<Column>,
    rows: Vec<Vec<Cell>>,
}

#[derive(Deserialize)]
struct Column {
    caption: String,
    #[serde(rename = "type")]
    kind: ColumnKind,
    #[serde(default)]
    decimals: Option<u8>,
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum ColumnKind {
    Text,
    Number,
    Int,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Cell {
    Empty(()),
    Number(f64),
    Text(String),
}

impl Column {
    fn decimals(&self) -> usize {
        match self.kind {
            ColumnKind::Number => usize::from(self.decimals.unwrap_or(2).min(10)),
            _ => 0,
        }
    }
}

impl Cell {
    /// What a column of numbers shows. Money arrives as a decimal text.
    fn number(&self) -> Option<f64> {
        match self {
            Self::Number(number) => Some(*number),
            Self::Text(text) => text.parse().ok().filter(|number: &f64| number.is_finite()),
            Self::Empty(()) => None,
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Number(number) => number.to_string(),
            Self::Empty(()) => String::new(),
        }
    }
}

pub async fn table(State(web): Web, asker: Asker, Sent(wanted): Sent<Export>) -> Result<Response, Problem> {
    let Export { format, filename, table } = wanted;
    if table.rows.iter().any(|row| row.len() != table.columns.len()) {
        return Err(Problem::unusable("A row of the table has another number of cells than the table has columns."));
    }
    let (ending, content_type) = match format {
        FileKind::Csv => ("csv", "text/csv; charset=utf-8"),
        FileKind::Xlsx => ("xlsx", "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
    };
    let name = format!("{}.{ending}", plain_name(&filename));
    let what = json!({ "rows": table.rows.len(), "columns": table.columns.len() });
    let entry = Entry::new(Action::Exported, &name).now_is(what);
    access::record(&mut *web.database.acquire().await?, &asker.doer, entry).await?;
    // a large table takes seconds, and other requests must not wait for it
    let made = tokio::task::spawn_blocking(move || match format {
        FileKind::Csv => Ok(csv(&table)),
        FileKind::Xlsx => xlsx(&table),
    });
    let bytes = made.await.map_err(Problem::fault)?.map_err(Problem::fault)?;
    let as_file = format!("attachment; filename=\"{name}\"");
    Ok(([(CONTENT_TYPE, content_type.to_string()), (CONTENT_DISPOSITION, as_file)], bytes).into_response())
}

fn plain_name(name: &str) -> String {
    let plain = |c: char| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') { c } else { '_' };
    let name: String = name.trim_start_matches('.').chars().take(100).map(plain).collect();
    if name.is_empty() { "table".into() } else { name }
}

/// Excel runs a text that starts like a formula, and a name of a client may come from outside.
fn harmless(text: &str) -> String {
    if text.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{text}") } else { text.to_string() }
}

fn csv(table: &Table) -> Vec<u8> {
    let quoted = |text: String| {
        let text = harmless(&text);
        if text.contains([',', '"', '\n', '\r']) { format!("\"{}\"", text.replace('"', "\"\"")) } else { text }
    };
    let cell = |(cell, column): (&Cell, &Column)| match cell.number() {
        Some(number) if column.kind != ColumnKind::Text => format!("{number:.*}", column.decimals()),
        _ => quoted(cell.text()),
    };
    let head = table.columns.iter().map(|column| quoted(column.caption.clone())).collect::<Vec<_>>();
    let rows = table.rows.iter().map(|row| row.iter().zip(&table.columns).map(cell).collect::<Vec<_>>());
    // the mark at the start tells Excel that it is UTF-8
    let mut out = String::from("\u{feff}");
    for line in std::iter::once(head).chain(rows) {
        out.push_str(&line.join(","));
        out.push_str("\r\n");
    }
    out.into_bytes()
}

fn xlsx(table: &Table) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    let bold = Format::new().set_bold();
    let number_format = |column: &Column| {
        let decimals = column.decimals();
        let form = if decimals == 0 { "#,##0".to_string() } else { format!("#,##0.{}", "0".repeat(decimals)) };
        Format::new().set_num_format(form)
    };
    let formats: Vec<Format> = table.columns.iter().map(number_format).collect();
    for (at, column) in (0_u16..).zip(&table.columns) {
        sheet.write_string_with_format(0, at, &column.caption, &bold)?;
    }
    for (line, row) in (1_u32..).zip(&table.rows) {
        for ((at, cell), (column, format)) in (0_u16..).zip(row).zip(table.columns.iter().zip(&formats)) {
            match cell.number() {
                _ if matches!(cell, Cell::Empty(())) => {}
                Some(number) if column.kind != ColumnKind::Text => {
                    sheet.write_number_with_format(line, at, number, format)?;
                }
                // a text cell is never run as a formula
                _ => {
                    sheet.write_string(line, at, cell.text())?;
                }
            }
        }
    }
    sheet.set_freeze_panes(1, 0)?;
    if let (Ok(rows), Some(last)) = (u32::try_from(table.rows.len()), table.columns.len().checked_sub(1)) {
        sheet.autofilter(0, 0, rows, u16::try_from(last).unwrap_or(u16::MAX))?;
    }
    sheet.autofit();
    book.save_to_buffer()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Table {
        let column = |caption: &str, kind| Column { caption: caption.into(), kind, decimals: None };
        let columns = vec![
            column("Client", ColumnKind::Text),
            column("MTM", ColumnKind::Number),
            column("Quantity", ColumnKind::Int),
        ];
        let rows = vec![
            vec![Cell::Text("A, \"one\"".into()), Cell::Text("1234.5".into()), Cell::Number(10.0)],
            vec![Cell::Text("=cmd()".into()), Cell::Number(-7.125), Cell::Empty(())],
        ];
        Table { columns, rows }
    }

    #[test]
    fn a_csv_file_quotes_and_never_runs_a_formula() {
        let text = String::from_utf8(csv(&sample())).unwrap();
        let expected = "\u{feff}Client,MTM,Quantity\r\n\"A, \"\"one\"\"\",1234.50,10\r\n'=cmd(),-7.12,\r\n";
        assert_eq!(text, expected);
    }

    #[test]
    fn an_excel_file_is_made_and_an_empty_table_too() {
        assert_eq!(xlsx(&sample()).unwrap()[..2], *b"PK");
        assert!(xlsx(&Table { rows: Vec::new(), ..sample() }).is_ok());
        assert!(xlsx(&Table { rows: Vec::new(), columns: Vec::new() }).is_ok());
    }

    #[test]
    fn the_name_of_the_file_is_plain() {
        assert_eq!(plain_name("../a \"b\"/c"), "_a__b__c");
        assert_eq!(plain_name("..."), "table");
    }
}
