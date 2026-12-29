//! A rule as the desk enters it.

use reference::{Fault, fault};

use super::condition::Condition;
use super::figure::{Figure, Part};
use crate::domain::alert::Severity;
use crate::domain::limit_line::Fields;

/// Of a name and of a message. An alert has to be read in one look.
const LONGEST: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleLine {
    /// Tells the rules apart, whatever its letters are, small or large.
    pub name: String,
    pub figure: Figure,
    pub condition: Condition,
    pub severity: Severity,
    /// Codes, sorted. The rule is for these clients and those of these broker accounts, and without any for everyone.
    pub clients: Vec<String>,
    pub broker_accounts: Vec<String>,
    /// Symbols, sorted. Empty: all.
    pub underlyings: Vec<String>,
    /// Stands at the end of the alert. Can be empty.
    pub message: String,
}

impl RuleLine {
    pub const FIELDS: [&str; 8] =
        ["name", "figure", "condition", "severity", "clients", "broker_accounts", "underlyings", "message"];

    pub fn read<'a>(field: impl Fn(&str) -> Option<&'a str>) -> Result<Self, Fault> {
        let fields = Fields(field);
        let text = |name: &'static str| match fields.text(name).unwrap_or_default() {
            long if long.chars().count() > LONGEST => fault(name, format!("it is longer than {LONGEST} letters")),
            text => Ok(text.to_string()),
        };
        let name = text("name")?;
        if name.is_empty() {
            return fault("name", "the rule needs one");
        }
        let Some(figure) = Figure::from_code(&fields.text("figure").unwrap_or_default().to_lowercase()) else {
            return fault("figure", "there is no such figure");
        };
        let condition = fields.text("condition").unwrap_or_default().parse();
        let condition = condition.or_else(|reason: String| fault("condition", reason))?;
        let severity = match fields.text("severity").map(str::to_lowercase) {
            None => Severity::Warning,
            Some(code) => match Severity::from_code(&code) {
                Some(severity) => severity,
                None => return fault("severity", "it is not warning or breach"),
            },
        };
        let names = |name| {
            let words = fields.text(name).unwrap_or_default().split_whitespace();
            let mut out: Vec<String> = words.map(str::to_uppercase).collect();
            out.sort_unstable();
            out.dedup();
            out
        };
        let underlyings = names("underlyings");
        if !underlyings.is_empty() && !matches!(figure.part, Part::Underlying | Part::Position) {
            return fault("underlyings", "this figure is not of one underlying");
        }
        Ok(Self {
            name,
            figure,
            condition,
            severity,
            clients: names("clients"),
            broker_accounts: names("broker_accounts"),
            underlyings,
            message: text("message")?,
        })
    }

    pub fn is_for(&self, client: &str, account: Option<&str>) -> bool {
        let has = |list: &[String], code: &str| list.binary_search_by(|c| c.as_str().cmp(code)).is_ok();
        (self.clients.is_empty() && self.broker_accounts.is_empty())
            || has(&self.clients, client)
            || account.is_some_and(|account| has(&self.broker_accounts, account))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(fields: &[(&str, &'static str)]) -> Result<RuleLine, Fault> {
        RuleLine::read(|name| fields.iter().find(|(field, _)| *field == name).map(|(_, text)| *text))
    }

    #[test]
    fn r28_a_rule_is_for_its_clients_and_those_of_its_broker_accounts_or_for_everyone() {
        let rule = |more: &[(&str, &'static str)]| {
            read(&[&[("name", "One"), ("figure", "MTM"), ("condition", "< 0")], more].concat()).unwrap()
        };
        let whom = |rule: &RuleLine| {
            [("C1", None), ("C2", Some("B1")), ("C3", Some("B2"))].map(|(client, account)| rule.is_for(client, account))
        };
        assert_eq!(whom(&rule(&[])), [true; 3]);
        assert_eq!(whom(&rule(&[("clients", "c3 c1  C3")])), [true, false, true]);
        assert_eq!(whom(&rule(&[("clients", "C1"), ("broker_accounts", "B1")])), [true, true, false]);
        assert_eq!(rule(&[]).severity, Severity::Warning, "unless the desk says otherwise");
    }

    #[test]
    fn e2_a_line_that_cannot_be_used_names_its_field() {
        let field = |more: &[(&str, &'static str)]| {
            let usual = [("name", "One"), ("figure", "mtm"), ("condition", "< 0")];
            read(&[more, &usual].concat()).unwrap_err().field
        };
        assert_eq!(field(&[("name", " ")]), "name");
        assert_eq!(field(&[("figure", "profit")]), "figure");
        assert_eq!(field(&[("condition", "0")]), "condition");
        assert_eq!(field(&[("severity", "alarm")]), "severity");
        assert_eq!(field(&[("underlyings", "NIFTY")]), "underlyings");
        let long: &'static str = "x".repeat(201).leak();
        assert_eq!(field(&[("message", long)]), "message");
    }
}
