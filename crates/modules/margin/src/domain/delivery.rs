//! Delivery margin: options on shares end in a delivery of the shares, and the exchange asks for a growing part of the
//! shares' cash margin in the last days before it.

use reference::Side;
use rust_decimal::{Decimal, dec};

/// Percent of the cash margin on the expiry day, with one trading day to go, and so on. The first step asks for more than
/// the second; the owner chose the steps as they are.
const STEPS: [Decimal; 6] = [dec!(100), dec!(80), dec!(60), dec!(40), dec!(20), dec!(25)];

/// How many trading days before the expiry the margin starts.
pub const LOOKS_AHEAD: usize = STEPS.len() - 1;

/// One position in an expiry of a share. `size` is negative when sold.
#[derive(Debug, Clone, Copy)]
pub struct Deliverable {
    pub size: Decimal,
    /// Call or put, and the strike. `None` for a future.
    pub option: Option<(Side, Decimal)>,
}

/// The part of the cash margin that is due with this many trading days to go. `None` when it is too early.
pub fn step(trading_days_left: usize) -> Option<Decimal> {
    STEPS.get(trading_days_left).copied()
}

/// How many shares the client has to pay margin for: those of the bought options that are in the money, as far as other
/// positions of the same expiry do not deliver the other way.
pub fn shares(price: Decimal, positions: &[Deliverable]) -> Decimal {
    let (mut bought_options, mut net) = (Decimal::ZERO, Decimal::ZERO);
    for Deliverable { size, option } in positions {
        // a call brings its buyer shares, a put takes them away
        net += match option {
            None => *size,
            Some((Side::Call, strike)) if *strike < price => *size,
            Some((Side::Put, strike)) if *strike > price => -*size,
            Some(_) => continue,
        };
        if option.is_some() && size.is_sign_positive() {
            bought_options += *size;
        }
    }
    bought_options.min(net.abs())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn future(size: i64) -> Deliverable {
        Deliverable { size: size.into(), option: None }
    }

    fn option(size: i64, side: Side, strike: Decimal) -> Deliverable {
        Deliverable { size: size.into(), option: Some((side, strike)) }
    }

    #[test]
    fn r9_the_part_starts_five_trading_days_before_expiry_and_ends_at_the_whole() {
        let steps: Vec<_> = (0..7).map(step).collect();
        let percent = |n: i64| Some(Decimal::from(n));
        assert_eq!(steps, [percent(100), percent(80), percent(60), percent(40), percent(20), percent(25), None]);
    }

    #[test]
    fn r9_only_bought_options_in_the_money_need_it() {
        let price = dec!(1000);
        assert_eq!(shares(price, &[option(500, Side::Call, dec!(950))]), dec!(500));
        assert_eq!(shares(price, &[option(500, Side::Put, dec!(1050))]), dec!(500));
        assert_eq!(shares(price, &[option(500, Side::Call, dec!(1000))]), dec!(0), "at the money");
        assert_eq!(shares(price, &[option(500, Side::Put, dec!(950))]), dec!(0));
        assert_eq!(shares(price, &[option(-500, Side::Call, dec!(950))]), dec!(0));
        assert_eq!(shares(price, &[future(500)]), dec!(0));
    }

    #[test]
    fn r9_what_delivers_the_other_way_is_set_off() {
        let price = dec!(1000);
        let call = option(500, Side::Call, dec!(950));
        assert_eq!(shares(price, &[call, future(-500)]), dec!(0));
        assert_eq!(shares(price, &[call, future(-300)]), dec!(200));
        assert_eq!(shares(price, &[call, option(500, Side::Put, dec!(1050))]), dec!(0));
        assert_eq!(shares(price, &[call, future(500)]), dec!(500), "the future pays its own margins");
    }
}
