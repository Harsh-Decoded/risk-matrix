//! How the positions stand as a whole, in words for the status page.

use std::fmt::Display;

use jiff::civil::Date;
use kernel::{Check, State};
use reference::in_words;

use crate::domain::live::Live;

const PART: &str = "Positions";
/// So many are named.
const SOME: usize = 5;

/// What there is to see in the positions, and what somebody should look at.
pub fn checks(live: &Live) -> Vec<Check> {
    let (clients, trades) = (live.book().clients.len(), live.trades());
    let day = in_words(live.day());
    let detail = format!("{day}: positions {}, clients {clients}, trades {trades}", live.len());
    let mut out = vec![Check::new(PART, State::Ok, detail)];
    let names = |is_one: fn(&crate::ClientBook) -> bool| {
        live.book().clients.iter().filter(|c| is_one(c)).map(|c| &c.client).collect::<Vec<_>>()
    };
    let mut warn = |name: &str, detail: Option<String>| {
        out.extend(detail.map(|detail| Check::new(name, State::Warning, detail)));
    };
    let sources: Vec<_> = live.book().missing_sources.iter().collect();
    warn(
        "Missing trades",
        some(&sources, "the files of these OMS sources cannot be read, so all positions are uncertain"),
    );
    warn("Codes without a client", some(&names(|c| c.pending), "no client in the list has them"));
    warn("Incomplete clients", some(&names(|c| !c.complete), "some of their lines have no contract that is known"));
    let in_doubt = live.in_doubt();
    warn("Positions without a price", (in_doubt > 0).then(|| format!("{in_doubt}, or their currency has no rate")));
    out
}

/// Why there are no positions.
pub fn no_opening(day: Date) -> Check {
    let detail = format!("the opening file of {} is not loaded, so there are no positions", in_words(day));
    Check::new(PART, State::Warning, detail)
}

fn some(names: &[impl Display], what: &str) -> Option<String> {
    let first = names.iter().take(SOME).map(ToString::to_string).collect::<Vec<_>>().join(", ");
    match names.len() {
        0 => None,
        n if n > SOME => Some(format!("{first} and {} more: {what}", n - SOME)),
        _ => Some(format!("{first}: {what}")),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_long_list_of_names_is_cut() {
        let names: Vec<Arc<str>> = (1..=7).map(|n| format!("C{n}").into()).collect();
        let of = |n: usize| some(&names.iter().take(n).collect::<Vec<_>>(), "a reason");
        assert_eq!(of(0), None);
        assert_eq!(of(2).unwrap(), "C1, C2: a reason");
        assert_eq!(of(7).unwrap(), "C1, C2, C3, C4, C5 and 2 more: a reason");
    }
}
