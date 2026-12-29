//! What people ask about margins beside what each client needs now.

use std::collections::HashSet;
use std::sync::Arc;

use kernel::Segment;
use market_data::Market;
use positions::Book;
use rust_decimal::Decimal;

use crate::application::bases::Bases;
use crate::application::prices::Shares;
use crate::domain::basis::{Basis, Kind, On};
use crate::domain::delivery::{Delivery, deliveries};
use crate::domain::margin::{Gap, Parts, Prices, margin};

/// What one lot of a contract needs from a client who holds nothing else.
#[derive(Debug, Clone, PartialEq)]
pub struct LotMargin {
    pub contract: i64,
    /// What the lot stands for: of an option, the value of what it depends on.
    pub value: Option<Decimal>,
    /// `Err` holds what is missing for it.
    pub bought: Result<Parts, Gap>,
    pub sold: Result<Parts, Gap>,
}

/// `market` is of the same day as the files. A contract that the day does not have is left out.
pub fn lot_margins(bases: &Bases, market: &Market, contracts: &[i64]) -> Vec<LotMargin> {
    let shares = Shares::new(&bases.day);
    let prices = shares.at(market);
    let wanted: HashSet<i64> = contracts.iter().copied().collect();
    let all = bases.day.days.values().flat_map(|d| d.contracts());
    all.filter(|c| wanted.contains(&c.id)).map(|c| of_a_lot(&bases.newest, c.id, c.terms.lot_size, &prices)).collect()
}

fn of_a_lot(basis: &Basis, contract: i64, lot: i64, prices: &impl Prices) -> LotMargin {
    let price = basis.contract(contract).and_then(|linked| {
        let price = match &linked.kind {
            Kind::Share(_) => prices.of_contract(contract),
            Kind::Derivative(terms) if terms.option.is_some() => terms.risk.as_ref()?.underlying_value,
            Kind::Derivative(terms) => terms.risk.as_ref().map(|risk| risk.value),
        };
        price.map(|price| price * linked.multiplier)
    });
    let parts = |quantity| {
        let margin = margin(basis, On::Today, [(contract, quantity)], prices);
        match margin.missing.first() {
            Some(missing) => Err(missing.what),
            None => Ok(margin.segments.first().map(|s| s.parts()).unwrap_or_default()),
        }
    };
    LotMargin { contract, value: price.map(|p| p * Decimal::from(lot)), bought: parts(lot), sold: parts(-lot) }
}

/// What becomes of a client's futures and options on one share at an expiry that is near.
#[derive(Debug, Clone, PartialEq)]
pub struct ClientDelivery {
    pub client: Arc<str>,
    pub segment: Segment,
    pub underlying: i64,
    pub due: Delivery,
}

/// The book and the market are of the same day as the files.
pub fn client_deliveries(bases: &Bases, market: &Market, book: &Book) -> Vec<ClientDelivery> {
    let shares = Shares::new(&bases.day);
    let prices = shares.at(market);
    let of_client = |client: &Arc<positions::ClientBook>| {
        let held = client.holdings.iter().map(|h| (h.contract, h.net()));
        let all = deliveries(&bases.newest, held, &prices).into_iter();
        let client = Arc::clone(&client.client);
        all.map(move |(segment, underlying, due)| ClientDelivery {
            client: Arc::clone(&client),
            segment,
            underlying,
            due,
        })
    };
    book.clients.iter().flat_map(of_client).collect()
}

#[cfg(test)]
mod tests {
    use positions::Holding;
    use reference::Side;
    use rust_decimal::dec;

    use super::*;
    use crate::domain::made_up::{Day, FEB, JAN, MONDAY};

    fn day(day: Day) -> (Bases, Market) {
        let snapshot = Arc::new(day.snapshot());
        (Bases::made_up(Arc::clone(&snapshot), day.basis()), Market::made_up(snapshot, []))
    }

    #[test]
    fn a_lot_that_is_sold_and_one_that_is_bought_have_their_own_margins() {
        let mut made_up = Day::new(MONDAY);
        let future = made_up.future(Segment::NseFo, "ALPHA", JAN);
        let option = made_up.option(Segment::NseFo, "ALPHA", JAN, Side::Call, dec!(900));
        let unknown = made_up.future(Segment::NseFo, "ALPHA", FEB);
        made_up.leave_out_of_the_file(unknown);
        let (bases, market) = day(made_up);
        let lots = lot_margins(&bases, &market, &[option, future, unknown, 99]);
        assert_eq!(lots.iter().map(|l| l.contract).collect::<Vec<_>>(), [future, option, unknown]);
        let lot = Decimal::from(bases.day.days[&Segment::NseFo].contracts()[0].terms.lot_size);
        assert_eq!(lots[0].value, Some(dec!(1000) * lot));
        assert_eq!(lots[0].sold.map(|p| p.total()), Ok(dec!(135) * lot));
        assert_eq!(lots[1].bought.map(|p| p.total()), Ok(dec!(0)), "a bought option needs none");
        assert!(lots[1].sold.is_ok_and(|p| p.total() > dec!(0)));
        assert_eq!((lots[2].value, lots[2].sold), (None, Err(Gap::Risk)));
    }

    #[test]
    fn everybody_with_shares_to_deliver_soon_is_found() {
        let mut made_up = Day::new(JAN);
        made_up.share("ALPHA", Some(dec!(20)));
        let near = made_up.future(Segment::NseFo, "ALPHA", JAN);
        let far = made_up.future(Segment::NseFo, "ALPHA", FEB);
        let (bases, market) = day(made_up);
        let holding = |contract, carried| Holding { contract, carried, ..Holding::default() };
        let book = Book::from_holdings(
            1,
            [("C1", vec![holding(near, -500), holding(far, 500)]), ("C2", vec![holding(far, 500)])],
        );
        let found = client_deliveries(&bases, &market, &book);
        assert_eq!(found.iter().map(|d| (&*d.client, d.due.expiry)).collect::<Vec<_>>(), [("C1", JAN)]);
        assert_eq!((found[0].due.shares, found[0].due.margin), (None, None), "nobody knows a price");
        assert_eq!(found[0].due.trading_days_left, 0);
    }
}
