//! Makes one alert of what the checks find again and again.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use jiff::{SignedDuration, Timestamp};

use crate::domain::alert::{Alert, Area, Reason, Severity, Subject};
use crate::domain::client::Checked;

/// A figure that dances around its limit must not give an alert each time.
const ENDS_AFTER: SignedDuration = SignedDuration::from_secs(30);

/// See `Finding::weight`.
type Weight = (Severity, bool);

struct Open {
    alert: Alert,
    /// What the desk was told last.
    told: Weight,
    /// What the last check found. `None`: nothing.
    now: Option<Weight>,
    /// Since when it has been less than the alert says.
    less_since: Option<Timestamp>,
}

/// The open alerts of a day.
#[derive(Default)]
pub struct Tracker {
    open: BTreeMap<Subject, Open>,
    /// Which checks are not sure, by client.
    unsure: HashMap<(Area, Arc<str>), HashSet<Reason>>,
    /// The number that an alert got last.
    last_number: i64,
}

impl Tracker {
    /// Goes on with alerts from before a restart. They stay until a check says otherwise. New ones get higher numbers
    /// than `last_number`.
    pub fn resume(alerts: impl IntoIterator<Item = Alert>, last_number: i64) -> Self {
        let open = alerts.into_iter().map(|alert| {
            let told = (alert.severity, false);
            (alert.subject.clone(), Open { alert, told, now: Some(told), less_since: None })
        });
        Self { open: open.collect(), unsure: HashMap::new(), last_number }
    }

    /// Takes in everything that the checks of one area found about somebody. Gives the alerts that are new or have
    /// become worse.
    pub fn see(&mut self, area: Area, who: &Arc<str>, checked: Checked, now: Timestamp) -> Vec<Alert> {
        let place = (area, Arc::clone(who));
        if checked.unsure.is_empty() {
            self.unsure.remove(&place);
        } else {
            self.unsure.insert(place, checked.unsure.iter().copied().collect());
        }
        for (_, open) in self.open.range_mut(Subject::first_of(who)..).take_while(|(subject, _)| subject.who == *who) {
            let reason = open.alert.subject.reason;
            if reason.area() == area && !checked.unsure.contains(&reason) {
                open.now = None;
            }
        }
        let mut news = Vec::new();
        for finding in checked.findings {
            let (severity, weight) = (finding.severity, finding.weight());
            let breached_at = (severity == Severity::Breach).then_some(now);
            match self.open.get_mut(&finding.subject) {
                Some(open) => {
                    open.now = Some(weight);
                    // what was traded is a record, so every new trade in it is told
                    let is_record = area == Area::BothSides && open.alert.message != finding.message;
                    open.alert.message = finding.message;
                    if weight > open.told || is_record {
                        open.told = weight;
                        open.alert.severity = severity;
                        open.alert.breached_at = open.alert.breached_at.or(breached_at);
                        news.push(open.alert.clone());
                    }
                }
                None => {
                    self.last_number += 1;
                    let alert = Alert {
                        number: self.last_number,
                        subject: finding.subject.clone(),
                        severity,
                        message: finding.message,
                        raised_at: now,
                        breached_at,
                        ended_at: None,
                    };
                    news.push(alert.clone());
                    self.open
                        .insert(finding.subject, Open { alert, told: weight, now: Some(weight), less_since: None });
                }
            }
        }
        news
    }

    /// Forgets who was unsure in this area. Its alerts stay as they are.
    pub fn forget_unsure(&mut self, area: Area) {
        self.unsure.retain(|(of, _), _| *of != area);
    }

    /// Lowers and ends what has been gone for long enough. Gives the alerts that changed.
    pub fn settle(&mut self, now: Timestamp) -> Vec<Alert> {
        let mut changed = Vec::new();
        self.open.retain(|_, open| {
            if open.now >= Some(open.told) {
                open.less_since = None;
                return true;
            }
            let since = *open.less_since.get_or_insert(now);
            if now.duration_since(since) < ENDS_AFTER {
                return true;
            }
            open.less_since = None;
            match open.now {
                Some(weight) => (open.told, open.alert.severity) = (weight, weight.0),
                None => open.alert.ended_at = Some(now),
            }
            changed.push(open.alert.clone());
            open.now.is_some()
        });
        changed
    }

    /// Who has an open alert of this area.
    pub fn who_has(&self, area: Area) -> impl Iterator<Item = &Arc<str>> {
        let mut last: Option<&Arc<str>> = None;
        self.open.keys().filter(move |s| s.reason.area() == area).map(|s| &s.who).filter(move |who| {
            let is_new = last != Some(*who);
            last = Some(who);
            is_new
        })
    }

    /// Who has an open alert of this area or something missing in it.
    pub fn knows(&self, area: Area) -> HashSet<Arc<str>> {
        let unsure = self.unsure.keys().filter(|(of, _)| *of == area).map(|(_, who)| who);
        self.who_has(area).chain(unsure).cloned().collect()
    }

    pub fn open(&self) -> impl Iterator<Item = &Alert> {
        self.open.values().map(|o| &o.alert)
    }

    /// How many have figures that are too low to be sure.
    pub fn unsure(&self, area: Area) -> usize {
        self.unsure.keys().filter(|(of, _)| *of == area).count()
    }
}

#[cfg(test)]
mod tests {
    use kernel::Segment;

    use super::*;
    use crate::domain::alert::{About, Finding};
    use crate::domain::limit::Limited;

    const LOSS: Reason = Reason::Limit(Limited::Loss);
    const MARGIN: Reason = Reason::Limit(Limited::MarginUsed);

    fn at(second: i64) -> Timestamp {
        Timestamp::from_second(1_798_000_000 + second).unwrap()
    }

    fn who(code: &str) -> Arc<str> {
        code.into()
    }

    fn finding(code: &str, reason: Reason, about: About, severity: Severity) -> Finding {
        let subject = Subject { who: who(code), reason, about };
        Finding { subject, severity, is_pressing: false, message: severity.code().into() }
    }

    fn found(findings: Vec<Finding>) -> Checked {
        Checked { findings, ..Checked::default() }
    }

    fn loss(severity: Severity) -> Checked {
        found(vec![finding("C1", LOSS, About::Everything, severity)])
    }

    #[test]
    fn r10_there_is_one_alert_while_something_holds() {
        let (mut tracker, client) = (Tracker::default(), who("C1"));
        let both = || {
            let in_segment = finding("C1", LOSS, About::Segment(Segment::Mcx), Severity::Warning);
            found(vec![finding("C1", LOSS, About::Everything, Severity::Warning), in_segment])
        };
        assert_eq!(tracker.see(Area::Client, &client, both(), at(0)).len(), 2);
        for second in 1..100 {
            assert_eq!(tracker.see(Area::Client, &client, both(), at(second)), []);
            assert_eq!(tracker.settle(at(second)), []);
        }
        // another client's checks say nothing about this one
        tracker.see(Area::Client, &who("C2"), Checked::default(), at(100));
        assert_eq!(tracker.settle(at(200)), []);
        assert_eq!((tracker.open().count(), tracker.who_has(Area::Client).count()), (2, 1));
    }

    #[test]
    fn r11_a_warning_that_becomes_a_breach_is_the_same_alert() {
        let (mut tracker, client) = (Tracker::default(), who("C1"));
        tracker.see(Area::Client, &client, loss(Severity::Warning), at(0));
        let worse = tracker.see(Area::Client, &client, loss(Severity::Breach), at(5)).remove(0);
        assert_eq!((worse.severity, worse.raised_at, worse.breached_at), (Severity::Breach, at(0), Some(at(5))));
        // a figure that dances around the limit gives nothing new
        for second in 6..80 {
            let severity = if second % 20 == 0 { Severity::Breach } else { Severity::Warning };
            assert_eq!(tracker.see(Area::Client, &client, loss(severity), at(second)), []);
            assert_eq!(tracker.settle(at(second)), []);
        }
        tracker.settle(at(81));
        let lower = tracker.settle(at(120)).remove(0);
        assert_eq!((lower.severity, lower.breached_at, lower.ended_at), (Severity::Warning, Some(at(5)), None));
        assert_eq!(tracker.see(Area::Client, &client, loss(Severity::Breach), at(130))[0].breached_at, Some(at(5)));
    }

    #[test]
    fn r11_an_alert_that_becomes_pressing_is_news_too() {
        let (mut tracker, client) = (Tracker::default(), who("C1"));
        let warning = |is_pressing| {
            let mut checked = loss(Severity::Warning);
            checked.findings[0].is_pressing = is_pressing;
            checked.findings[0].message = if is_pressing { "over" } else { "near" }.into();
            checked
        };
        tracker.see(Area::Client, &client, warning(false), at(0));
        assert_eq!(tracker.see(Area::Client, &client, warning(true), at(5))[0].message, "over");
        assert_eq!(tracker.see(Area::Client, &client, warning(true), at(6)), []);
        tracker.see(Area::Client, &client, warning(false), at(7));
        assert_eq!(tracker.settle(at(7)), []);
        let lower = tracker.settle(at(40)).remove(0);
        assert_eq!((lower.message.as_str(), lower.ended_at), ("near", None));
        assert_eq!(tracker.settle(at(80)), []);
    }

    #[test]
    fn r12_an_alert_ends_when_its_reason_has_been_gone_for_30_seconds() {
        let (mut tracker, client) = (Tracker::default(), who("C1"));
        tracker.see(Area::Client, &client, loss(Severity::Breach), at(0));
        tracker.see(Area::Client, &client, Checked::default(), at(10));
        assert_eq!(tracker.settle(at(10)), []);
        assert_eq!(tracker.settle(at(39)), []);
        let ended = tracker.settle(at(40)).remove(0);
        assert_eq!((ended.raised_at, ended.ended_at), (at(0), Some(at(40))));
        assert_eq!(tracker.open().count(), 0);
        // the reason is back: a new alert
        assert_eq!(tracker.see(Area::Client, &client, loss(Severity::Breach), at(50))[0].raised_at, at(50));
        // gone for a moment only
        tracker.see(Area::Client, &client, Checked::default(), at(60));
        tracker.settle(at(60));
        tracker.see(Area::Client, &client, loss(Severity::Breach), at(80));
        assert_eq!(tracker.settle(at(95)), []);
        tracker.see(Area::Client, &client, Checked::default(), at(96));
        assert_eq!(tracker.settle(at(96)), []);
        assert_eq!(tracker.settle(at(120)), []);
    }

    #[test]
    fn e3_an_alert_stays_while_nobody_can_say_whether_its_reason_is_gone() {
        let (mut tracker, client) = (Tracker::default(), who("C1"));
        let margin = finding("C1", MARGIN, About::Everything, Severity::Breach);
        let loss = finding("C1", LOSS, About::Everything, Severity::Breach);
        tracker.see(Area::Client, &client, found(vec![margin, loss]), at(0));
        tracker.see(Area::Client, &client, Checked { unsure: vec![MARGIN], ..Checked::default() }, at(1));
        assert_eq!(tracker.unsure(Area::Client), 1);
        tracker.settle(at(1));
        let ended = tracker.settle(at(500));
        assert_eq!(ended.iter().map(|a| a.subject.reason).collect::<Vec<_>>(), [LOSS]);
        tracker.see(Area::Client, &client, Checked::default(), at(501));
        assert_eq!(tracker.unsure(Area::Client), 0);
        tracker.settle(at(501));
        assert_eq!(tracker.settle(at(531)).len(), 1);
    }

    #[test]
    fn it_knows_who_has_an_alert_or_something_missing() {
        let mut tracker = Tracker::default();
        tracker.see(Area::Client, &who("C1"), loss(Severity::Breach), at(0));
        tracker.see(Area::Client, &who("C2"), Checked { unsure: vec![MARGIN], ..Checked::default() }, at(0));
        tracker.see(Area::Client, &who("C3"), Checked::default(), at(0));
        assert_eq!(tracker.knows(Area::Client), [who("C1"), who("C2")].into());
        assert_eq!(tracker.knows(Area::Bans), [].into());
    }

    #[test]
    fn checks_of_one_area_say_nothing_about_another() {
        let (mut tracker, client) = (Tracker::default(), who("C1"));
        let banned = found(vec![finding("C1", Reason::Banned, About::Underlying(7), Severity::Warning)]);
        tracker.see(Area::Bans, &client, banned, at(0));
        tracker.see(Area::Client, &client, loss(Severity::Breach), at(0));
        tracker.see(Area::Client, &client, Checked::default(), at(1));
        assert_eq!((tracker.settle(at(1)).len(), tracker.settle(at(60)).len()), (0, 1));
        assert_eq!(tracker.who_has(Area::Bans).count() + tracker.who_has(Area::Client).count(), 1);
    }

    #[test]
    fn r14_after_a_restart_an_open_alert_goes_on() {
        let (mut before, client) = (Tracker::default(), who("C1"));
        let raised = before.see(Area::Client, &client, loss(Severity::Breach), at(0));
        let mut after = Tracker::resume(raised, 1);
        // nothing ends before the first check
        assert_eq!(after.settle(at(1000)), []);
        assert_eq!(after.see(Area::Client, &client, loss(Severity::Breach), at(1001)), []);
        assert_eq!(after.open().next().unwrap().raised_at, at(0));
        let new = after.see(
            Area::Client,
            &who("C2"),
            found(vec![finding("C2", LOSS, About::Everything, Severity::Warning)]),
            at(2),
        );
        assert_eq!(new[0].number, 2);
    }
}
