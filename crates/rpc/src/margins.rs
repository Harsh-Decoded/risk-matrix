use std::sync::Arc;

use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("margins.v1");
}

use crate::Connection;
use wire::margins_client::MarginsClient;
use wire::margins_server::{Margins, MarginsServer};
use wire::{ExplainRequest, ExplainResponse};

/// Gives the steps of the margin of a code. `Err` holds the reason in words.
pub type MarginSource = Arc<dyn Fn(&str) -> Result<String, String> + Send + Sync>;

pub struct MarginService(MarginSource);

pub fn server(source: MarginSource) -> MarginsServer<MarginService> {
    MarginsServer::new(MarginService(source))
}

#[tonic::async_trait]
impl Margins for MarginService {
    async fn explain(&self, request: Request<ExplainRequest>) -> Result<Response<ExplainResponse>, Status> {
        let text = (self.0)(&request.into_inner().code).map_err(Status::failed_precondition)?;
        Ok(Response::new(ExplainResponse { text }))
    }
}

/// `Err` holds the reason in words.
pub async fn explain(channel: Connection, code: String) -> Result<String, String> {
    match MarginsClient::new(channel).explain(ExplainRequest { code }).await {
        Ok(answer) => Ok(answer.into_inner().text),
        Err(e) if e.code() == tonic::Code::FailedPrecondition => Err(e.message().into()),
        Err(e) => Err(crate::problem(&e)),
    }
}
