use std::sync::Arc;

use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("margins.v1");
}

use crate::Connection;
use wire::margins_client::MarginsClient;
use wire::margins_server::{Margins, MarginsServer};
pub use wire::{Delivery, LotMargin, LotSide};
use wire::{
    ExplainRequest, ExplainResponse, FindLotMarginsRequest, FindLotMarginsResponse, ListDeliveriesRequest,
    ListDeliveriesResponse,
};

/// Knows the margins. `Err` holds the reason in words why there is no answer.
pub trait MarginSource: Send + Sync + 'static {
    /// The steps of the margin of a client or a broker account.
    fn explain(&self, code: &str) -> Result<String, String>;
    fn deliveries(&self) -> Result<Vec<Delivery>, String>;
    fn lot_margins(&self, contracts: &[i64]) -> Result<Vec<LotMargin>, String>;
}

pub struct MarginService<S>(Arc<S>);

pub fn server<S: MarginSource>(source: S) -> MarginsServer<MarginService<S>> {
    MarginsServer::new(MarginService(Arc::new(source)))
}

impl<S: MarginSource> MarginService<S> {
    /// On a thread of its own, because some of it takes longer than an answer may hold up the others.
    async fn ask<T: Send + 'static>(
        &self,
        question: impl FnOnce(&S) -> Result<T, String> + Send + 'static,
    ) -> Result<T, Status> {
        let source = Arc::clone(&self.0);
        let answer = tokio::task::spawn_blocking(move || question(&source)).await;
        answer.map_err(|e| Status::internal(e.to_string()))?.map_err(Status::failed_precondition)
    }
}

#[tonic::async_trait]
impl<S: MarginSource> Margins for MarginService<S> {
    async fn explain(&self, request: Request<ExplainRequest>) -> Result<Response<ExplainResponse>, Status> {
        let code = request.into_inner().code;
        let text = self.ask(move |source| source.explain(&code)).await?;
        Ok(Response::new(ExplainResponse { text }))
    }

    async fn list_deliveries(
        &self,
        _: Request<ListDeliveriesRequest>,
    ) -> Result<Response<ListDeliveriesResponse>, Status> {
        let all = self.ask(S::deliveries).await?;
        Ok(Response::new(ListDeliveriesResponse { all }))
    }

    async fn find_lot_margins(
        &self,
        request: Request<FindLotMarginsRequest>,
    ) -> Result<Response<FindLotMarginsResponse>, Status> {
        let contracts = request.into_inner().contracts;
        let all = self.ask(move |source| source.lot_margins(&contracts)).await?;
        Ok(Response::new(FindLotMarginsResponse { all }))
    }
}

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoAnswer {
    /// Core says so, in words.
    Refused(String),
    /// Core cannot be asked, in words that follow its name.
    Away(String),
}

impl From<Status> for NoAnswer {
    fn from(e: Status) -> Self {
        match e.code() {
            tonic::Code::FailedPrecondition => Self::Refused(e.message().into()),
            _ => Self::Away(crate::problem(&e)),
        }
    }
}

impl std::fmt::Display for NoAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Self::Refused(reason) | Self::Away(reason)) = self;
        f.write_str(reason)
    }
}

pub async fn explain(channel: Connection, code: String) -> Result<String, NoAnswer> {
    Ok(MarginsClient::new(channel).explain(ExplainRequest { code }).await?.into_inner().text)
}

pub async fn deliveries(channel: Connection) -> Result<Vec<Delivery>, NoAnswer> {
    Ok(MarginsClient::new(channel).list_deliveries(ListDeliveriesRequest {}).await?.into_inner().all)
}

pub async fn lot_margins(channel: Connection, contracts: Vec<i64>) -> Result<Vec<LotMargin>, NoAnswer> {
    Ok(MarginsClient::new(channel).find_lot_margins(FindLotMarginsRequest { contracts }).await?.into_inner().all)
}
