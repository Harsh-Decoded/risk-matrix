//! Lines of text laid out in columns, for the commands.

/// Texts stand left in the columns of `texts`, numbers right in all others.
pub fn in_columns<const N: usize>(
    titles: [&str; N],
    texts: &[usize],
    rows: impl IntoIterator<Item = [String; N]>,
) -> String {
    let lines: Vec<[String; N]> = std::iter::once(titles.map(String::from)).chain(rows).collect();
    let widths: [usize; N] =
        std::array::from_fn(|column| lines.iter().map(|l| l[column].chars().count()).max().unwrap_or(0));
    let mut out = String::new();
    for line in lines {
        let cells = line.iter().zip(widths).enumerate().map(|(column, (text, width))| {
            if texts.contains(&column) { format!("{text:<width$}") } else { format!("{text:>width$}") }
        });
        out.push_str(cells.collect::<Vec<_>>().join("  ").trim_end());
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_stand_left_and_numbers_right() {
        let rows = [["a", "1"], ["long", "100"]].map(|r| r.map(String::from));
        assert_eq!(in_columns(["Name", "Net"], &[0], rows), "Name  Net\na       1\nlong  100\n");
    }
}
