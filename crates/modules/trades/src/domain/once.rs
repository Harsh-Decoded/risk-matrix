//! One trade of the exchange can stand in the files of several order systems. It counts from one file only.

use std::collections::HashSet;

/// A line with a certain trade of the exchange. `counts` is what was decided so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report<'a> {
    pub file: i64,
    pub trade_id: &'a str,
    pub counts: bool,
}

/// Which of the lines with one trade count, in the order in which they were first read. The file that counts already
/// goes on doing so, and otherwise it is the first one. A file can split the trade over several trade IDs.
pub fn who_counts(reports: &[Report]) -> Vec<bool> {
    let Some(first) = reports.iter().find(|r| r.counts).or(reports.first()) else { return Vec::new() };
    let mut out = vec![false; reports.len()];
    let mut taken = HashSet::new();
    // what counts stays, so that a repeated line never moves a trade from one line to another
    for wanted in [true, false] {
        for (at, r) in reports.iter().enumerate() {
            if r.file == first.file && r.counts == wanted && taken.insert(r.trade_id) {
                out[at] = true;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(reports: &[(i64, &str, bool)]) -> Vec<bool> {
        let reports: Vec<Report> =
            reports.iter().map(|(file, trade_id, counts)| Report { file: *file, trade_id, counts: *counts }).collect();
        who_counts(&reports)
    }

    #[test]
    fn t3_a_trade_from_two_sources_counts_once() {
        assert_eq!(counts(&[(1, "A", false), (2, "A", false)]), [true, false]);
        assert_eq!(counts(&[(1, "A", false), (2, "A", true)]), [false, true], "the one that counts already goes on");
        assert_eq!(counts(&[(1, "A", true), (2, "B", false)]), [true, false], "another client does not double it");
    }

    #[test]
    fn t3_a_trade_that_a_file_splits_counts_for_each_trade_id() {
        assert_eq!(
            counts(&[(1, "A", true), (1, "B", false), (2, "A", false), (2, "B", false)]),
            [true, true, false, false]
        );
        assert_eq!(counts(&[(1, "A", false), (1, "A", false)]), [true, false], "a line that is there twice");
    }

    #[test]
    fn t3_when_the_source_that_counted_drops_the_trade_the_other_one_takes_over() {
        // the line of file 1 is gone, and those of file 2 and 3 are left
        assert_eq!(counts(&[(2, "A", false), (3, "A", false)]), [true, false]);
        assert_eq!(counts(&[]), Vec::<bool>::new());
    }
}
