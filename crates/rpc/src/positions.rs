use std::sync::Arc;

use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("positions.v1");
}

use crate::Connection;
use wire::positions_client::PositionsClient;
use wire::positions_server::{Positions, PositionsServer};
pub use wire::{Booked, FindClientRequest, FindClientResponse, Greeks, Money, Position, Total};

/// `Err` holds the reason in words.
pub type PositionSource = Arc<dyn Fn(FindClientRequest) -> Result<FindClientResponse, String> + Send + Sync>;

pub struct PositionService(PositionSource);

pub fn server(source: PositionSource) -> PositionsServer<PositionService> {
    PositionsServer::new(PositionService(source))
}

#[tonic::async_trait]
impl Positions for PositionService {
    async fn find_client(&self, request: Request<FindClientRequest>) -> Result<Response<FindClientResponse>, Status> {
        (self.0)(request.into_inner()).map(Response::new).map_err(Status::failed_precondition)
    }
}

/// `Err` holds the reason in words.
pub async fn find_client(channel: Connection, request: FindClientRequest) -> Result<FindClientResponse, String> {
    match PositionsClient::new(channel).find_client(request).await {
        Ok(answer) => Ok(answer.into_inner()),
        Err(e) if e.code() == tonic::Code::FailedPrecondition => Err(e.message().into()),
        Err(e) => Err(crate::problem(&e)),
    }
}
