//! The margins of everybody at one moment, and what stands behind each of them in words.

use std::collections::BTreeMap;
use std::sync::Arc;

use jiff::Timestamp;
use kernel::ist;
use reference::{Snapshot, in_words};
use rust_decimal::Decimal;

use crate::application::bases::Bases;
use crate::domain::account::AccountMargin;
use crate::domain::basis::On;
use crate::domain::explain::{explain, explain_alone, explain_cross, line};
use crate::domain::live::ClientMargin;
use crate::domain::peak::{Peak, PeakOf};

/// All margins at one moment. Nothing in it changes: newer ones take its place.
#[derive(Clone)]
pub struct Margins {
    /// The contracts and clients that the margins are of.
    pub day: Arc<Snapshot>,
    /// The files that they were calculated with.
    pub bases: Arc<Bases>,
    pub at: Timestamp,
    /// Order systems whose trades cannot be read. While there is one, no margin is complete.
    pub missing_sources: Vec<String>,
    pub clients: BTreeMap<Arc<str>, Arc<ClientMargin>>,
    pub accounts: BTreeMap<Arc<str>, Arc<AccountMargin>>,
    pub peaks: BTreeMap<Arc<str>, Vec<(PeakOf, Peak)>>,
}

impl Margins {
    /// Every step of the margin of a client or a broker account. `None` when nobody with positions has this code.
    pub fn explain(&self, code: &str) -> Option<String> {
        let at = ist::from_utc(self.at);
        let heading = |who: &str| format!("{who} {code}, {} at {}\n\n", in_words(at.date()), at.strftime("%H:%M:%S"));
        if let Some(margin) = self.clients.get(code) {
            return Some(heading("Client") + &self.of_client(code, margin));
        }
        self.accounts.get(code).map(|margin| heading("Broker account") + &self.of_account(code, margin))
    }

    fn tell_what_is_missing(&self, out: &mut String, has_all_positions: bool, some: &str) {
        if !self.missing_sources.is_empty() {
            *out += &format!("\nNOT COMPLETE. The trades of {} cannot be read.\n", self.missing_sources.join(", "));
        } else if !has_all_positions {
            *out += &format!("\nNOT COMPLETE. {some}, see the commands positions and left-out.\n");
        }
    }

    fn of_client(&self, code: &str, margin: &ClientMargin) -> String {
        let mut out = explain(&margin.now, &self.bases.newest, On::Today, &self.day);
        self.tell_what_is_missing(&mut out, margin.has_all_positions, "Some positions of this client are missing");
        out.push('\n');
        if !Arc::ptr_eq(&self.bases.newest, &self.bases.first) {
            line(&mut out, 0, "With the first files", margin.for_the_peak.total(), "which the peak is measured by");
        }
        line(&mut out, 0, "Tomorrow", margin.tomorrow.total(), "without what expires today");
        for (of, peak) in self.peaks.get(code).into_iter().flatten() {
            let (indent, what) = match of {
                PeakOf::Everything => (0, "Highest today".to_string()),
                PeakOf::Segment(segment) => (2, segment.to_string()),
            };
            let incomplete = if peak.is_complete { "" } else { ", not complete" };
            let file = peak.file.as_ref().map_or_else(String::new, |f| format!(", with {f}"));
            let note = format!("at {}{file}{incomplete}", ist::from_utc(peak.at).strftime("%H:%M:%S"));
            line(&mut out, indent, &what, peak.margin, &note);
        }
        if !margin.alone.is_empty() {
            out.push('\n');
            out += &explain_alone(&margin.alone, &self.day);
        }
        out
    }

    fn of_account(&self, code: &str, margin: &AccountMargin) -> String {
        let mut out = explain(&margin.margin, &self.bases.newest, On::Today, &self.day);
        self.tell_what_is_missing(&mut out, margin.has_all_positions, "Some positions of its clients are missing");
        out.push('\n');
        if self.day.broker_accounts.iter().any(|a| a.has_cross_margin && a.code == code) {
            out += &explain_cross(&margin.cross, margin.margin.total(), &self.day);
            out.push('\n');
        }
        line(&mut out, 0, "Its clients one by one", margin.of_clients, "");
        let saved = margin.saved_by_netting();
        let note = if saved < Decimal::ZERO { "the netted positions need more" } else { "" };
        line(&mut out, 0, "Saved by netting", saved, note);
        out
    }
}
