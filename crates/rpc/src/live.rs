use std::pin::Pin;
use std::sync::Arc;

use tokio::sync::mpsc;
use tokio_stream::Stream;
use tokio_stream::wrappers::ReceiverStream;
use tonic::{Request, Response, Status, Streaming};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("live.v1");
}

use crate::Connection;
use wire::live_client::LiveClient;
use wire::live_server::{Live, LiveServer};
pub use wire::{
    Account, Accounts, Alert, Alerts, Client, Contract, ContractMargin, Funds, Greeks, Margin, Mark, Money, Parts,
    Peak, Position, SegmentMargin, State, Underlying, UnderlyingMargin, Update, Usage,
};

/// Everything about every client in one message is more than gRPC takes unasked.
const LARGEST: usize = 256 * 1024 * 1024;

/// Starts to send updates, until the other side is gone.
pub type LiveSource = Arc<dyn Fn(mpsc::Sender<Update>) + Send + Sync>;

pub struct LiveService(LiveSource);

pub fn server(source: LiveSource) -> LiveServer<LiveService> {
    LiveServer::new(LiveService(source)).max_encoding_message_size(LARGEST)
}

#[tonic::async_trait]
impl Live for LiveService {
    type WatchStream = Pin<Box<dyn Stream<Item = Result<Update, Status>> + Send>>;

    async fn watch(&self, _: Request<wire::WatchRequest>) -> Result<Response<Self::WatchStream>, Status> {
        // a reader that is slow holds up only its own updates
        let (sender, updates) = mpsc::channel(1);
        (self.0)(sender);
        let updates = tokio_stream::StreamExt::map(ReceiverStream::new(updates), Ok);
        Ok(Response::new(Box::pin(updates)))
    }
}

/// `Err` holds the reason in words.
pub async fn watch(channel: Connection) -> Result<Streaming<Update>, String> {
    let mut client = LiveClient::new(channel).max_decoding_message_size(LARGEST);
    client.watch(wire::WatchRequest {}).await.map(Response::into_inner).map_err(|e| crate::problem(&e))
}
