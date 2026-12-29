//! What contracts would gain if prices moved at once.

use jiff::Timestamp;

use super::{Market, Role};
use crate::domain::option_price::Shock;

impl Market {
    /// What one unit would gain with each of `shocks`. A share and a future move from `price`, an option from what it is
    /// worth at its volatility, so without a shock nobody gains. `None` when that is not known, or when nobody asked for
    /// the option's Greeks.
    pub fn gains(&self, contract_id: i64, price: Option<f64>, shocks: &[Shock], now: Timestamp) -> Option<Vec<f64>> {
        let slot = self.slot(contract_id)?;
        let gains = |gain: &dyn Fn(Shock) -> f64| Some(shocks.iter().map(|shock| gain(*shock)).collect());
        match &self.place(slot).role {
            // the exchange has said what it is worth, and nothing moves that any more
            Role::Future { expiry, .. } if now >= *expiry => gains(&|_| 0.0),
            Role::Option(option) if now >= option.expiry => gains(&|_| 0.0),
            Role::Cash { .. } | Role::Future { .. } => {
                let price = price?;
                gains(&|shock| price * shock.price)
            }
            Role::Option(option) => {
                let volatility = self.quote(slot).greeks?.volatility;
                let moment = option.moment(self.forward(option, now)?.0, now);
                gains(&|shock| moment.gain(volatility, shock))
            }
        }
    }
}
