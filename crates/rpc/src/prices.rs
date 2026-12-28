use std::sync::Arc;

use tonic::transport::Channel;
use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("prices.v1");
}

use wire::prices_client::PricesClient;
use wire::prices_server::{Prices, PricesServer};
pub use wire::{FindQuotesRequest, FindQuotesResponse, Greeks, Quote};

/// `Err` holds the reason in words.
pub type PriceSource = Arc<dyn Fn(FindQuotesRequest) -> Result<FindQuotesResponse, String> + Send + Sync>;

pub struct PriceService(PriceSource);

pub fn server(source: PriceSource) -> PricesServer<PriceService> {
    PricesServer::new(PriceService(source))
}

#[tonic::async_trait]
impl Prices for PriceService {
    async fn find_quotes(&self, request: Request<FindQuotesRequest>) -> Result<Response<FindQuotesResponse>, Status> {
        (self.0)(request.into_inner()).map(Response::new).map_err(Status::failed_precondition)
    }
}

/// `Err` holds the reason in words.
pub async fn find_quotes(channel: Channel, request: FindQuotesRequest) -> Result<FindQuotesResponse, String> {
    match PricesClient::new(channel).find_quotes(request).await {
        Ok(answer) => Ok(answer.into_inner()),
        Err(e) if e.code() == tonic::Code::FailedPrecondition => Err(e.message().into()),
        Err(e) => Err(crate::problem(&e)),
    }
}
