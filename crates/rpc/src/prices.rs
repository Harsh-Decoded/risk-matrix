use std::sync::Arc;

use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("prices.v1");
}

use crate::{Connection, NoAnswer};
use wire::prices_client::PricesClient;
use wire::prices_server::{Prices, PricesServer};
pub use wire::{FindQuotesRequest, FindQuotesResponse, Greeks, ListedQuote, Quote};
use wire::{ListQuotesRequest, ListQuotesResponse};

/// Knows the prices. `Err` holds the reason in words why there is no answer.
pub trait PriceSource: Send + Sync + 'static {
    fn find(&self, request: &FindQuotesRequest) -> Result<FindQuotesResponse, String>;
    fn list(&self, contracts: &[i64]) -> Result<Vec<ListedQuote>, String>;
}

pub struct PriceService<S>(Arc<S>);

pub fn server<S: PriceSource>(source: S) -> PricesServer<PriceService<S>> {
    PricesServer::new(PriceService(Arc::new(source)))
}

#[tonic::async_trait]
impl<S: PriceSource> Prices for PriceService<S> {
    async fn find_quotes(&self, request: Request<FindQuotesRequest>) -> Result<Response<FindQuotesResponse>, Status> {
        self.0.find(request.get_ref()).map(Response::new).map_err(Status::failed_precondition)
    }

    async fn list_quotes(&self, request: Request<ListQuotesRequest>) -> Result<Response<ListQuotesResponse>, Status> {
        let quotes = self.0.list(&request.get_ref().contracts).map_err(Status::failed_precondition)?;
        Ok(Response::new(ListQuotesResponse { quotes }))
    }
}

pub async fn find_quotes(channel: Connection, request: FindQuotesRequest) -> Result<FindQuotesResponse, NoAnswer> {
    Ok(PricesClient::new(channel).find_quotes(request).await?.into_inner())
}

pub async fn list_quotes(channel: Connection, contracts: Vec<i64>) -> Result<Vec<ListedQuote>, NoAnswer> {
    Ok(PricesClient::new(channel).list_quotes(ListQuotesRequest { contracts }).await?.into_inner().quotes)
}
