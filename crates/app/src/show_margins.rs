//! What core answers to questions about margins, and the command that prints the live margin of a client or a broker
//! account.

use std::process::ExitCode;

use anyhow::{Result, anyhow};
use margin::{ClientDelivery, Gap, Parts};
use rpc::margins::{Delivery, LotMargin, LotSide, MarginSource, explain};
use rust_decimal::Decimal;

use crate::live_margins::{CurrentMargins, Sources, Together};
use crate::node::Role;
use crate::settings::Installation;

/// What core answers.
pub struct Answers {
    pub margins: CurrentMargins,
    /// What the margins follow from.
    pub sources: Sources,
}

impl Answers {
    fn together(&self) -> Result<Together, String> {
        self.sources.clone().together().ok_or_else(|| NO_MARGINS.into())
    }
}

const NO_MARGINS: &str = "there are no margins yet, the state of the programs says why";

impl MarginSource for Answers {
    fn explain(&self, code: &str) -> Result<String, String> {
        let margins = self.margins.borrow().clone().ok_or(NO_MARGINS)?;
        let code = code.trim().to_uppercase();
        margins.explain(&code).ok_or_else(|| format!("nobody with positions has the code {code}"))
    }

    fn deliveries(&self) -> Result<Vec<Delivery>, String> {
        let (bases, market, book) = self.together()?;
        let symbol = |underlying| bases.day.underlyings.get(&underlying).map(|u| u.symbol.clone()).unwrap_or_default();
        let all = margin::client_deliveries(&bases, &market, &book).into_iter();
        Ok(all.map(|delivery| delivery_on_the_wire(&delivery, symbol(delivery.underlying))).collect())
    }

    fn lot_margins(&self, contracts: &[i64]) -> Result<Vec<LotMargin>, String> {
        let (bases, market, _) = self.together()?;
        let all = margin::lot_margins(&bases, &market, contracts).into_iter();
        Ok(all
            .map(|lot| LotMargin {
                contract: lot.contract,
                value: lot.value.map(text),
                bought: Some(side(lot.bought)),
                sold: Some(side(lot.sold)),
            })
            .collect())
    }
}

fn text(number: Decimal) -> String {
    number.normalize().to_string()
}

fn delivery_on_the_wire(ClientDelivery { client, segment, due, .. }: &ClientDelivery, underlying: String) -> Delivery {
    Delivery {
        client: client.to_string(),
        segment: segment.code().into(),
        underlying,
        expiry: due.expiry.to_string(),
        trading_days_left: u32::try_from(due.trading_days_left).unwrap_or(u32::MAX),
        shares: due.shares.map(|s| text(s.net)),
        charged: due.shares.map(|s| text(s.charged)),
        price: due.price.map(text),
        rate: due.rate.map(text),
        step: text(due.step),
        margin: due.margin.map(text),
    }
}

fn side(parts: Result<Parts, Gap>) -> LotSide {
    match parts {
        Ok(parts) => LotSide {
            missing: String::new(),
            total: text(parts.total()),
            span: text(parts.span),
            exposure: text(parts.exposure),
            additional: text(parts.additional),
            tender: text(parts.tender),
            cash: text(parts.cash),
            delivery: text(parts.delivery),
        },
        Err(gap) => LotSide { missing: gap.in_words().into(), ..LotSide::default() },
    }
}

/// The command.
pub async fn print(site: &Installation, code: String) -> Result<ExitCode> {
    let core = rpc::channel(site.paths.socket(Role::Core.name()));
    print!("{}", explain(core, code).await.map_err(|problem| anyhow!("core: {problem}"))?);
    Ok(ExitCode::SUCCESS)
}
