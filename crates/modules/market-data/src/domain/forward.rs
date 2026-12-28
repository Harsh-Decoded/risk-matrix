//! The price for delivery at an expiry, which options are measured against.
//!
//! It is the price of the future with that expiry. Where there is none, it lies between the prices around it, moved in
//! proportion to the time. Not every one of these prices moves all the time: the index stands still once the shares have
//! closed, and some futures trade once an hour. So the distance between a future and its underlying is remembered, and
//! whichever of them moved last carries the others along.

use jiff::Timestamp;

/// A price of the underlying this old says nothing about a future that trades now.
const LIVE_FOR_SECONDS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    price: f64,
    at: Timestamp,
}

#[derive(Debug, Clone)]
struct Future {
    expiry: Timestamp,
    seen: Option<Seen>,
    /// Its price divided by that of the underlying, when it last traded while the underlying was live.
    ratio: Option<f64>,
    /// The same at yesterday's close, for as long as there is none of today.
    yesterdays_ratio: Option<f64>,
}

impl Future {
    fn ratio(&self) -> Option<f64> {
        self.ratio.or(self.yesterdays_ratio)
    }
}

/// What is known today about an underlying and its futures on one exchange.
#[derive(Debug, Clone)]
pub struct Curve {
    spot: Option<Seen>,
    /// The earliest expiry first.
    futures: Vec<Future>,
    /// Options on commodities become the next future when they expire, so no other price counts for them.
    into_future: bool,
}

impl Curve {
    pub fn new(expiries: impl IntoIterator<Item = Timestamp>, into_future: bool) -> Self {
        let mut futures: Vec<Future> = expiries
            .into_iter()
            .map(|expiry| Future { expiry, seen: None, ratio: None, yesterdays_ratio: None })
            .collect();
        futures.sort_by_key(|f| f.expiry);
        Self { spot: None, futures, into_future }
    }

    /// The same futures without a price, which so far are as far from the underlying as they were yesterday.
    pub fn next_day(&self) -> Self {
        let mut out = Self::new(self.futures.iter().map(|f| f.expiry), self.into_future);
        for (new, old) in out.futures.iter_mut().zip(&self.futures) {
            new.yesterdays_ratio = old.ratio;
        }
        out
    }

    /// The underlying itself has a new price. Prices of zero and below cannot carry anything.
    pub fn spot_moved(&mut self, price: f64, at: Timestamp) {
        self.spot = (price > 0.0).then_some(Seen { price, at });
    }

    pub fn future_moved(&mut self, expiry: Timestamp, price: f64, at: Timestamp) {
        let live = self.spot.filter(|s| at.as_second() - s.at.as_second() <= LIVE_FOR_SECONDS);
        let Some(future) = self.futures.iter_mut().find(|f| f.expiry == expiry) else { return };
        future.seen = (price > 0.0).then_some(Seen { price, at });
        if let (Some(seen), Some(spot)) = (future.seen, live) {
            future.ratio = Some(seen.price / spot.price);
        }
    }

    pub fn ratios(&self) -> Vec<(Timestamp, f64)> {
        self.futures.iter().filter_map(|f| Some((f.expiry, f.ratio?))).collect()
    }

    /// Brings back a ratio of earlier today, unless there is a newer one.
    pub fn remember_ratio(&mut self, expiry: Timestamp, ratio: f64) {
        if let Some(future) = self.futures.iter_mut().find(|f| f.expiry == expiry && f.ratio.is_none()) {
            future.ratio = Some(ratio);
        }
    }

    /// `None` when nothing is known that could tell it.
    pub fn forward(&self, expiry: Timestamp, now: Timestamp) -> Option<f64> {
        if self.into_future {
            return self.futures.iter().find(|f| f.expiry >= expiry).and_then(|f| f.seen).map(|s| s.price);
        }
        let spot = self.spot_now();
        let priced = |f: &Future| Some((f.expiry, self.future_now(f, spot)?));
        if let Some(own) = self.futures.iter().find(|f| f.expiry == expiry).and_then(priced) {
            return Some(own.1);
        }
        let points: Vec<(Timestamp, f64)> =
            spot.map(|price| (now, price)).into_iter().chain(self.futures.iter().filter_map(priced)).collect();
        let after = points.iter().position(|(at, _)| *at > expiry).unwrap_or(points.len());
        match (&points[..after], &points[after..]) {
            ([], []) => None,
            ([], [next, ..]) => Some(next.1),
            ([only], []) => Some(only.1),
            ([first, .., last], []) => Some(at_same_growth(*first, *last, expiry)),
            ([.., before], [next, ..]) => Some(at_same_growth(*before, *next, expiry)),
        }
    }

    /// The price of the underlying, carried along by the newest future once it stands still.
    fn spot_now(&self) -> Option<f64> {
        let newest = self.futures.iter().filter_map(|f| Some((f.seen?, f.ratio()?))).max_by_key(|(seen, _)| seen.at);
        match (self.spot, newest) {
            (Some(spot), Some((future, ratio))) if future.at.as_second() - spot.at.as_second() > LIVE_FOR_SECONDS => {
                Some(future.price / ratio)
            }
            (spot, _) => spot.map(|s| s.price),
        }
    }

    fn future_now(&self, future: &Future, spot: Option<f64>) -> Option<f64> {
        let newest = self.futures.iter().filter_map(|f| f.seen).chain(self.spot).map(|s| s.at).max();
        match (spot, future.ratio()) {
            (Some(spot), Some(ratio)) if newest > future.seen.map(|s| s.at) => Some(spot * ratio),
            _ => future.seen.map(|s| s.price),
        }
    }
}

/// The price at `at` on the line of even growth through two points.
fn at_same_growth(a: (Timestamp, f64), b: (Timestamp, f64), at: Timestamp) -> f64 {
    let seconds = |t: Timestamp| (t.as_second() - a.0.as_second()) as f64;
    a.1 * (b.1 / a.1).powf(seconds(at) / seconds(b.0))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;
    use kernel::ist;

    use super::*;

    const WEEKLY: i8 = 5;
    const MONTHLY: i8 = 30;

    fn day(day: i8, hour: i8, minute: i8) -> Timestamp {
        ist::at(date(2026, 11, day), hour, minute)
    }

    fn expiry(on: i8) -> Timestamp {
        day(on, 15, 30)
    }

    fn near(a: Option<f64>, b: f64) {
        assert!(a.is_some_and(|a| (a - b).abs() < 0.01), "{a:?} is not {b}");
    }

    /// Index at 24,000 and the monthly future at 24,120.
    fn index() -> Curve {
        let mut c = Curve::new([expiry(MONTHLY)], false);
        c.spot_moved(24_000.0, day(1, 10, 0));
        c.future_moved(expiry(MONTHLY), 24_120.0, day(1, 10, 0));
        c
    }

    #[test]
    fn an_option_is_measured_against_the_future_of_its_expiry() {
        near(index().forward(expiry(MONTHLY), day(1, 10, 0)), 24_120.0);
    }

    #[test]
    fn a_weekly_option_lies_between_index_and_future_in_proportion_to_the_days() {
        // 4 days and 5.5 hours of 29 days and 5.5 hours
        let share = (4.0 + 5.5 / 24.0) / (29.0 + 5.5 / 24.0);
        near(index().forward(expiry(WEEKLY), day(1, 10, 0)), 24_000.0 * (24_120.0f64 / 24_000.0).powf(share));
        near(index().forward(expiry(WEEKLY), day(1, 10, 0)), 24_017.33);
    }

    #[test]
    fn after_the_index_has_stopped_the_future_carries_it() {
        let mut c = index();
        c.future_moved(expiry(MONTHLY), 24_361.2, day(1, 15, 40));
        // the future rose by 1%, so did everything else
        let now = day(1, 15, 40);
        let before = index().forward(expiry(WEEKLY), now).unwrap();
        near(c.forward(expiry(WEEKLY), now), before * 1.01);
    }

    #[test]
    fn a_future_that_rarely_trades_follows_its_underlying() {
        let mut c = index();
        c.spot_moved(24_240.0, day(1, 11, 0));
        near(c.forward(expiry(MONTHLY), day(1, 11, 0)), 24_120.0 * 1.01);
        c.future_moved(expiry(MONTHLY), 24_350.0, day(1, 11, 0));
        near(c.forward(expiry(MONTHLY), day(1, 11, 0)), 24_350.0);
    }

    #[test]
    fn a_future_without_a_trade_today_is_as_far_from_the_underlying_as_yesterday() {
        let mut c = index().next_day();
        let now = day(2, 9, 15);
        assert_eq!(c.forward(expiry(MONTHLY), now), None, "no price of yesterday counts as one of today");
        c.spot_moved(24_240.0, now);
        near(c.forward(expiry(MONTHLY), now), 24_120.0 * 1.01);
        assert!(c.ratios().is_empty());
        c.remember_ratio(expiry(MONTHLY), 1.01);
        near(c.forward(expiry(MONTHLY), now), 24_240.0 * 1.01);
    }

    #[test]
    fn an_expiry_between_or_after_the_futures_follows_their_growth() {
        let mut c = Curve::new([expiry(20), expiry(10)], false);
        let now = day(1, 10, 0);
        c.future_moved(expiry(10), 100.0, now);
        near(c.forward(expiry(5), now), 100.0);
        near(c.forward(expiry(25), now), 100.0);
        c.future_moved(expiry(20), 121.0, now);
        near(c.forward(expiry(15), now), 110.0);
        near(c.forward(expiry(30), now), 146.41);
    }

    #[test]
    fn a_commodity_option_is_measured_against_the_future_it_becomes() {
        let mut c = Curve::new([expiry(10), expiry(20)], true);
        let now = day(1, 10, 0);
        c.future_moved(expiry(10), 100.0, now);
        assert_eq!(c.forward(expiry(15), now), None, "the next future has no price yet");
        c.future_moved(expiry(20), 121.0, now);
        near(c.forward(expiry(15), now), 121.0);
    }

    #[test]
    fn without_any_price_there_is_no_forward() {
        let mut c = Curve::new([expiry(MONTHLY)], false);
        assert_eq!(c.forward(expiry(MONTHLY), day(1, 10, 0)), None);
        c.future_moved(expiry(MONTHLY), -3.0, day(1, 10, 0));
        assert_eq!(c.forward(expiry(MONTHLY), day(1, 10, 0)), None, "a price below zero carries nothing");
        c.spot_moved(24_000.0, day(1, 10, 0));
        near(c.forward(expiry(MONTHLY), day(1, 10, 0)), 24_000.0);
    }
}
