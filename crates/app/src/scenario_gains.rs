//! Core's answer to what positions would gain in the desk's scenarios.

use std::sync::Arc;

use jiff::Timestamp;
use limits::Shocks;
use market_data::{Market, Shock};
use positions::Positions;
use rpc::scenarios::{self, ContractGains, FindGainsRequest, FindGainsResponse, ScenarioSource};
use tokio::sync::watch;

pub fn source(positions: Arc<Positions>, market: watch::Receiver<Option<Arc<Market>>>) -> ScenarioSource {
    Arc::new(move |request| {
        let newest = market.borrow().clone();
        let market = newest.ok_or("there are no prices yet")?;
        let answer = positions.read(|live| {
            let clients = (!request.of_everybody).then_some(&*request.clients);
            let gains = limits::scenario_gains(live, &market, &all_shocks(request), clients, Timestamp::now());
            let all = gains.into_iter().map(|of| ContractGains {
                contract: of.contract,
                is_known: of.gains.is_some(),
                gains: of.gains.unwrap_or_default(),
            });
            FindGainsResponse { day: live.day().to_string(), all: all.collect() }
        });
        answer.ok_or_else(|| "there are no positions yet".into())
    })
}

fn all_shocks(request: &FindGainsRequest) -> Vec<Shocks> {
    let shock = |of: &scenarios::Shock| Shock { price: of.price, volatility: of.volatility };
    let shocks = |of: &scenarios::Scenario| Shocks {
        usual: shock(&of.usual.unwrap_or_default()),
        own: of.own.iter().map(|(symbol, own)| (symbol.clone(), shock(own))).collect(),
    };
    request.scenarios.iter().map(shocks).collect()
}
