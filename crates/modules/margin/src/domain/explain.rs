//! A margin step by step, for a person who wants to follow it.

use std::collections::BTreeMap;
use std::fmt::Write;

use kernel::Segment;
use reference::{Identity, SegmentDay, Side, Snapshot, in_words};
use rust_decimal::Decimal;

use crate::domain::basis::{Basis, On};
use crate::domain::cross::CrossMargin;
use crate::domain::margin::{Margin, Parts, SegmentMargin};
use crate::domain::span::Span;

pub fn explain(margin: &Margin, basis: &Basis, on: On, day: &Snapshot) -> String {
    let mut out = String::new();
    for segment in &margin.segments {
        explain_segment(&mut out, segment, basis, on, day);
    }
    line(&mut out, 0, "Total margin", margin.total(), "");
    let delivery: Decimal = margin.segments.iter().map(|s| s.parts().delivery).sum();
    if !delivery.is_zero() {
        line(&mut out, 0, "Delivery margin", delivery, "comes on top and is in no total");
    }
    if !margin.missing.is_empty() {
        out.push_str("\nNOT COMPLETE. Without these the margin is too low:\n");
        for missing in &margin.missing {
            let name = contract_name(day, missing.contract);
            let _ = writeln!(out, "  {name}: {}", missing.what.in_words());
        }
    }
    out
}

/// What each position would need alone, by contract.
pub fn explain_alone(alone: &BTreeMap<i64, Option<Decimal>>, day: &Snapshot) -> String {
    let mut out = String::from("Each position alone\n");
    for (contract, margin) in alone {
        let name = contract_name(day, *contract);
        match margin {
            Some(margin) => line(&mut out, 2, "", *margin, &name),
            None => {
                let _ = writeln!(out, "  {:>40}  {name}", "not known");
            }
        }
    }
    out
}

/// What an account saves by cross margin, and what is left to pay.
pub fn explain_cross(cross: &CrossMargin, total: Decimal, day: &Snapshot) -> String {
    let mut out = String::from("Cross margin\n");
    for offset in &cross.offsets {
        let _ = writeln!(out, "  {}: {} % is to be paid", offset.kind.in_words(), offset.percent.normalize());
        for (contract, quantity) in &offset.taken {
            let _ = writeln!(out, "    {quantity:>10}  {}", contract_name(day, *contract));
        }
    }
    line(&mut out, 2, "Saved", cross.saved, if cross.offsets.is_empty() { "nothing offsets" } else { "" });
    line(&mut out, 0, "Total with cross margin", total - cross.saved, "");
    out
}

fn contract_name(day: &Snapshot, id: i64) -> String {
    let find = |(segment, d): (&Segment, &SegmentDay)| {
        d.contracts().iter().find(|c| c.id == id).map(|c| format!("{segment} {}", name(&c.identity)))
    };
    day.days.iter().find_map(find).unwrap_or_else(|| format!("contract {id}"))
}

fn explain_segment(out: &mut String, margin: &SegmentMargin, basis: &Basis, on: On, day: &Snapshot) {
    let rules = &basis.segments[&margin.segment];
    let date = rules.date(on).map(in_words).unwrap_or_default();
    let _ = write!(out, "{} on {date}", margin.segment);
    if let Some(file) = &rules.file {
        let old = if file.is_old { ", which is of the trading day before" } else { "" };
        let _ = write!(out, ", with {}{old}", file.name);
    }
    out.push('\n');
    for u in &margin.underlyings {
        let symbol = day.underlyings.get(&u.underlying).map_or("?", |known| known.symbol.as_str());
        let _ = writeln!(out, "  {symbol}");
        for span in &u.spans {
            line(out, 4, "SPAN", span.margin, &steps(span));
        }
        parts(out, &u.parts);
    }
    let sum = margin.parts();
    let note = if sum.span < Decimal::ZERO { "a SPAN margin below zero counts as zero" } else { "" };
    line(out, 2, "Total", sum.total(), note);
    out.push('\n');
}

fn parts(out: &mut String, parts: &Parts) {
    let Parts { span: _, exposure, additional, tender, cash, delivery } = *parts;
    for (what, amount, note) in [
        ("Exposure", exposure, ""),
        ("Additional", additional, ""),
        ("Tender", tender, ""),
        ("Cash", cash, ""),
        ("Delivery", delivery, "in no total"),
    ] {
        if !amount.is_zero() {
            line(out, 4, what, amount, note);
        }
    }
}

fn steps(span: &Span) -> String {
    let mut steps = match span.worst_scenario {
        Some(scenario) => format!("scan risk {} in scenario {scenario}", rupees(span.scan_risk)),
        None => "no scenario loses".to_string(),
    };
    if !span.month_spread_charge.is_zero() {
        let _ = write!(steps, ", plus {} for spreads between expiries", rupees(span.month_spread_charge));
    }
    if !span.short_option_minimum.is_zero() {
        let _ = write!(steps, ", at least {} for sold options", rupees(span.short_option_minimum));
    }
    if !span.net_option_value.is_zero() {
        let _ = write!(steps, ", less {} as the value of the options", rupees(span.net_option_value));
    }
    steps
}

pub fn line(out: &mut String, indent: usize, what: &str, amount: Decimal, note: &str) {
    let width = 24 - indent;
    let text = format!("{:indent$}{what:<width$}{:>18}  {note}", "", rupees(amount));
    out.push_str(text.trim_end());
    out.push('\n');
}

fn rupees(amount: Decimal) -> String {
    format!("{amount:.2}")
}

pub fn name(identity: &Identity) -> String {
    match identity {
        Identity::Cash { symbol, series } => match series {
            Some(series) => format!("{symbol} {series}"),
            None => symbol.clone(),
        },
        Identity::Future { symbol, expiry } => format!("{symbol} {} future", in_words(*expiry)),
        Identity::Option { symbol, expiry, strike, side } => {
            let side = if *side == Side::Call { "call" } else { "put" };
            format!("{symbol} {} {} {side}", in_words(*expiry), strike.normalize())
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use rust_decimal::dec;

    use super::*;
    use crate::domain::cross::cross_margin;
    use crate::domain::made_up::*;
    use crate::domain::margin::margin;

    #[test]
    fn every_step_of_a_margin_can_be_followed() {
        let mut day = Day::new(MONDAY);
        let future = day.future(Segment::NseFo, "ALPHA", JAN);
        let option = day.option(Segment::NseFo, "ALPHA", JAN, Side::Call, dec!(900));
        let unknown = day.future(Segment::NseFo, "ALPHA", FEB);
        day.leave_out_of_the_file(unknown);
        let basis = day.basis();
        let positions = [(future, 100), (option, -10), (unknown, 1)];
        let margin = margin(&basis, On::Today, positions, &SharePrice(dec!(1000)));
        let text = explain(&margin, &basis, On::Today, &day.snapshot());
        let expected = "\
NSE F&O on 04 Jan 2027, with made up
  ALPHA
    SPAN                          10900.00  scan risk 9900.00 in scenario 13, less -1000.00 as the value of the options
    Exposure                       3850.00
  Total                           14750.00

Total margin                      14750.00

NOT COMPLETE. Without these the margin is too low:
  NSE F&O ALPHA 25 Feb 2027 future: the SPAN file does not have it
";
        assert_eq!(text, expected, "\n{text}");
    }

    #[test]
    fn r11_the_offsets_of_cross_margin_can_be_followed() {
        let mut day = Day::new(MONDAY);
        let (future, share) = (day.future(Segment::NseFo, "ALPHA", JAN), day.share("ALPHA", Some(dec!(20))));
        let (basis, prices) = (day.basis(), SharePrice(dec!(1000)));
        let positions = BTreeMap::from([(future, -100), (share, 100)]);
        let whole = margin(&basis, On::Today, positions.clone(), &prices);
        let cross = cross_margin(&basis, &positions, &whole, &prices);
        let expected = "\
Cross margin
  future against its share: 25 % is to be paid
          -100  NSE F&O ALPHA 28 Jan 2027 future
           100  NSE cash ALPHA EQ
  Saved                           25125.00
Total with cross margin            8375.00
";
        let text = explain_cross(&cross, whole.total(), &day.snapshot());
        assert_eq!(text, expected, "\n{text}");
    }
}
