//! Lists of the desk that count as one line, because a line that is left out would go unseen.

use reference::files::{FileProblem, Lines};

/// Fails with the first line that cannot be used. The list can be empty: this way the desk takes back all of it.
pub fn whole<T>(lines: Lines<T>) -> Result<Lines<Vec<T>>, FileProblem> {
    if let Some((reason, at)) = lines.bad.reasons().next() {
        return Err(FileProblem::Unreadable(format!("line {}: {reason}", at.first_line)));
    }
    let mut out = Lines::default();
    out.add(1, Ok(lines.good));
    Ok(out)
}
