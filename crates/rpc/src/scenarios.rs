use std::sync::Arc;

use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("scenarios.v1");
}

use crate::{Connection, NoAnswer};
use wire::scenarios_client::ScenariosClient;
use wire::scenarios_server::{Scenarios, ScenariosServer};
pub use wire::{ContractGains, FindGainsRequest, FindGainsResponse, Scenario, Shock};

/// `Err` holds the reason in words why there is no answer.
pub type ScenarioSource = Arc<dyn Fn(&FindGainsRequest) -> Result<FindGainsResponse, String> + Send + Sync>;

pub struct ScenarioService(ScenarioSource);

pub fn server(source: ScenarioSource) -> ScenariosServer<ScenarioService> {
    ScenariosServer::new(ScenarioService(source))
}

#[tonic::async_trait]
impl Scenarios for ScenarioService {
    /// On a thread of its own, because it takes longer than an answer may hold up the others.
    async fn find_gains(&self, request: Request<FindGainsRequest>) -> Result<Response<FindGainsResponse>, Status> {
        let source = Arc::clone(&self.0);
        let answer = tokio::task::spawn_blocking(move || source(request.get_ref())).await;
        let answer = answer.map_err(|e| Status::internal(e.to_string()))?;
        answer.map(Response::new).map_err(Status::failed_precondition)
    }
}

pub async fn find_gains(channel: Connection, request: FindGainsRequest) -> Result<FindGainsResponse, NoAnswer> {
    Ok(ScenariosClient::new(channel).find_gains(request).await?.into_inner())
}
