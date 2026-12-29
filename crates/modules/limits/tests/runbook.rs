//! The desk writes its rules from the runbook, so every figure has to stand there.

use limits::Figure;

const RUNBOOK: &str = include_str!("../../../../docs/runbooks/limits-and-alerts.md");
const BEGINNINGS: [&str; 6] = ["options_", "futures_", "shares_", "segment_", "underlying_", "position_"];

#[test]
fn r28_the_runbook_has_every_figure_with_the_beginnings_that_it_can_have() {
    let codes: Vec<String> = Figure::all().map(Figure::code).collect();
    let mut rows = 0;
    for row in RUNBOOK.lines().skip_while(|line| *line != "| Figure | What it is | Beginnings |").skip(2) {
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let [_, figure, _, may_begin, _] = cells[..] else { break };
        let figure = figure.trim_matches('`');
        let expected = |beginning: &str| {
            may_begin == "none, or any" || may_begin.split(", ").any(|b| b.trim_matches('`') == beginning)
        };
        for beginning in BEGINNINGS {
            let code = format!("{beginning}{figure}");
            assert_eq!(codes.contains(&code), expected(beginning), "{code}");
        }
        assert_eq!(codes.iter().any(|code| code == figure), may_begin.starts_with("none"), "{figure}");
        rows += codes.iter().filter(|code| BEGINNINGS.iter().any(|b| **code == format!("{b}{figure}"))).count();
        rows += usize::from(codes.iter().any(|code| code == figure));
    }
    assert_eq!(rows, codes.len(), "a figure is missing in the runbook");
}
