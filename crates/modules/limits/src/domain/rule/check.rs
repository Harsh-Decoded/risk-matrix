//! Compares the figures of one client with a rule.

use std::sync::Arc;

use rust_decimal::Decimal;

use super::Rule;
use super::condition::PLACES;
use super::figure::{Counted, Part};
use crate::domain::alert::{About, Finding, Reason, Subject};
use crate::domain::client::Checked;
use crate::domain::words::number;

/// One figure at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Value {
    pub about: About,
    /// `None` when it cannot be said at all.
    pub amount: Option<Decimal>,
    /// False when something is missing in it.
    pub is_certain: bool,
}

impl Value {
    /// `amount` in % of `whole`. Of nothing, or of less than nothing, every amount is more than any share.
    pub fn share(amount: Decimal, whole: Decimal) -> Decimal {
        let beyond = match amount {
            up if up > Decimal::ZERO => Decimal::MAX,
            down if down < Decimal::ZERO => Decimal::MIN,
            _ => return Decimal::ZERO,
        };
        if whole <= Decimal::ZERO {
            return beyond;
        }
        amount.checked_div(whole).and_then(|s| s.checked_mul(Decimal::ONE_HUNDRED)).unwrap_or(beyond)
    }
}

/// `place` names a part of the positions.
pub fn check(
    who: &Arc<str>,
    rule: &Rule,
    values: impl IntoIterator<Item = Value>,
    place: impl Fn(About) -> String,
    out: &mut Checked,
) {
    let reason = Reason::Rule(rule.id);
    let mut is_certain = true;
    for value in values {
        is_certain &= value.is_certain && value.amount.is_some();
        // compared as it is written, so that nobody wonders about 80 % that is more than 80
        let Some(amount) = value.amount.map(|a| a.round_dp(PLACES)) else { continue };
        if rule.line.condition.holds(amount) {
            let subject = Subject { who: Arc::clone(who), reason, about: value.about };
            let message = message(rule, amount, &place(value.about));
            out.findings.push(Finding { subject, severity: rule.line.severity, is_pressing: false, message });
        }
    }
    if !is_certain {
        out.unsure.push(reason);
    }
}

/// `Large loss: MTM in NSE F&O -₹2,50,000 (rule: < -₹2,00,000). Call the client`
fn message(rule: &Rule, amount: Decimal, place: &str) -> String {
    let line = &rule.line;
    let figure = match line.figure.part {
        Part::Segment | Part::Underlying | Part::Position => line.figure.title().to_string(),
        _ => line.figure.name(),
    };
    let counted = |amount: Decimal| in_words(amount, line.figure.measure.counted());
    let place = if place.is_empty() { String::new() } else { format!(" {place}") };
    let end = if line.message.is_empty() { String::new() } else { format!(". {}", line.message) };
    let condition = line.condition.in_words(counted);
    format!("{}: {figure}{place} {} (rule: {condition}){end}", line.name, counted(amount))
}

fn in_words(amount: Decimal, counted: Counted) -> String {
    let sign = if amount < Decimal::ZERO { "-" } else { "" };
    match counted {
        Counted::Rupees => format!("{sign}₹{}", number(amount.abs())),
        Counted::Percent if amount.abs() == Decimal::MAX => format!("{sign}(more than all)"),
        Counted::Percent => format!("{} %", number(amount)),
        Counted::Number => number(amount),
    }
}

#[cfg(test)]
mod tests {
    use kernel::Segment;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::rule::line::RuleLine;

    fn rule(figure: &str, condition: &str, message: &str) -> Rule {
        let line = RuleLine::read(|name| {
            Some(match name {
                "name" => "Large loss",
                "figure" => figure,
                "condition" => condition,
                "message" => message,
                _ => return None,
            })
        });
        Rule { id: 7, line: line.unwrap() }
    }

    fn found(rule: &Rule, values: &[(About, Option<Decimal>, bool)]) -> Checked {
        let values = values.iter().map(|(about, amount, is_certain)| Value {
            about: *about,
            amount: *amount,
            is_certain: *is_certain,
        });
        let place = |about| match about {
            About::Segment(segment) => format!("in {segment}"),
            _ => String::new(),
        };
        let mut out = Checked::default();
        check(&"C1".into(), rule, values, place, &mut out);
        out
    }

    #[test]
    fn r28_every_part_that_meets_the_condition_has_its_own_alert() {
        let rule = rule("segment_mtm", "< -200000", "Call the client");
        let of = |segment, amount| (About::Segment(segment), Some(amount), true);
        let values =
            [of(Segment::NseFo, dec!(-250000.5)), of(Segment::Mcx, dec!(-200000)), of(Segment::BseFo, dec!(-900000))];
        let checked = found(&rule, &values);
        let about: Vec<_> = checked.findings.iter().map(|f| f.subject.about).collect();
        assert_eq!(about, [About::Segment(Segment::NseFo), About::Segment(Segment::BseFo)]);
        assert_eq!(checked.findings[0].subject.reason, Reason::Rule(7));
        assert_eq!(
            checked.findings[0].message,
            "Large loss: MTM in NSE F&O -₹2,50,000.5 (rule: < -₹2,00,000). Call the client"
        );
        assert_eq!(checked.unsure, []);
    }

    #[test]
    fn r28_a_figure_is_compared_as_it_is_written() {
        let rule = rule("margin_percent", "> 80", "");
        let of = |amount| found(&rule, &[(About::Everything, Some(amount), true)]).findings;
        assert_eq!(of(dec!(80.004)), []);
        assert_eq!(of(dec!(80.006))[0].message, "Large loss: margin of the funds 80.01 % (rule: > 80 %)");
    }

    #[test]
    fn e3_what_is_known_counts_and_what_is_missing_leaves_the_rule_unsure() {
        let rule = rule("position_quantity", "> 10", "");
        let of = |amount, is_certain| found(&rule, &[(About::Contract(1), amount, is_certain)]);
        let checked = of(Some(dec!(11)), false);
        assert_eq!((checked.findings.len(), checked.unsure.as_slice()), (1, &[Reason::Rule(7)][..]));
        let checked = of(None, true);
        assert_eq!((checked.findings.len(), checked.unsure.len()), (0, 1));
    }

    #[test]
    fn a2_without_funds_every_amount_is_more_than_any_share() {
        assert_eq!(Value::share(dec!(5), dec!(200)), dec!(2.5));
        assert_eq!(Value::share(dec!(0), dec!(0)), dec!(0));
        let rule = rule("margin_percent", "> 1000", "");
        for funds in [dec!(0), dec!(-5), dec!(0.0000000000000000000000001)] {
            let share = Value::share(dec!(10000), funds);
            let checked = found(&rule, &[(About::Everything, Some(share), true)]);
            assert!(checked.findings[0].message.contains("(more than all)"), "{}", checked.findings[0].message);
        }
        assert_eq!(Value::share(dec!(-1), dec!(0)), Decimal::MIN);
    }
}
