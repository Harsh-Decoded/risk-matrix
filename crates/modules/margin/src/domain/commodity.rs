//! What MCX asks for on top of SPAN: percentages of the value, which it sets by expiry and by side of the market.

use rust_decimal::Decimal;

use crate::domain::span::paise;

/// Percent for bought and for sold positions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BySide {
    pub bought: Decimal,
    pub sold: Decimal,
}

/// The percentages of one expiry of a commodity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommodityRate {
    pub extreme_loss: BySide,
    pub additional: BySide,
    pub special: BySide,
    /// In the days before the expiry in which a delivery can be offered.
    pub tender: Decimal,
    /// From the expiry until the delivery is settled.
    pub delivery: Decimal,
}

/// The margins of one position in rupees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CommodityCharges {
    pub extreme_loss: Decimal,
    pub additional: Decimal,
    pub tender: Decimal,
    pub delivery: Decimal,
}

/// The charges on `size` units, negative when sold. `value` is the price of the future, for an option that of the future
/// it depends on. A bought option has paid all it can lose.
pub fn charges(rate: &CommodityRate, size: Decimal, value: Decimal, is_option: bool) -> CommodityCharges {
    let sold = size.is_sign_negative();
    if is_option && !sold {
        return CommodityCharges::default();
    }
    let of = |sides: BySide| if sold { sides.sold } else { sides.bought };
    let amount = |percent: Decimal| paise(size.abs() * value * percent / Decimal::ONE_HUNDRED);
    CommodityCharges {
        extreme_loss: amount(of(rate.extreme_loss)),
        additional: amount(of(rate.additional) + of(rate.special)),
        tender: amount(rate.tender),
        delivery: amount(rate.delivery),
    }
}

#[cfg(test)]
mod tests {
    use rust_decimal::dec;

    use super::*;

    const RATE: CommodityRate = CommodityRate {
        extreme_loss: BySide { bought: dec!(1), sold: dec!(1.25) },
        additional: BySide { bought: dec!(0), sold: dec!(2) },
        special: BySide { bought: dec!(3), sold: dec!(0) },
        tender: dec!(5),
        delivery: dec!(20),
    };

    #[test]
    fn r7_each_side_pays_its_own_percentages() {
        let bought = charges(&RATE, dec!(100), dec!(6000), false);
        let expected = CommodityCharges {
            extreme_loss: dec!(6000),
            additional: dec!(18000),
            tender: dec!(30000),
            delivery: dec!(120000),
        };
        assert_eq!(bought, expected);
        let sold = charges(&RATE, dec!(-100), dec!(6000), false);
        assert_eq!((sold.extreme_loss, sold.additional, sold.tender), (dec!(7500), dec!(12000), dec!(30000)));
    }

    #[test]
    fn r5_bought_options_pay_nothing_and_sold_ones_pay_like_the_future() {
        assert_eq!(charges(&RATE, dec!(100), dec!(6000), true), CommodityCharges::default());
        assert_eq!(charges(&RATE, dec!(-100), dec!(6000), true), charges(&RATE, dec!(-100), dec!(6000), false));
    }
}
