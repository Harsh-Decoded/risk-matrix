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
    Account, Accounts, Alert, Alerts, BanHolder, BannedStock, Bans, Client, Contract, ContractMargin, Funds, Greeks,
    IndexOptions, IndexPosition, IndexUsage, Margin, MarginFile, MarginFiles, Mark, Money, NearBan, Parts, Peak,
    Position, SegmentMargin, State, Underlying, UnderlyingMargin, Update, Usage,
};

/// A position as browsers get it: there are tens of thousands, and names would make them three times as long.
/// Contract, carried, bought, sold, average, whether it is in doubt, money and Greeks in the order of the messages.
#[derive(serde::Serialize)]
struct PositionLine(i64, i64, i64, i64, Option<i64>, bool, Option<[i64; 8]>, Option<[f64; 4]>);

impl From<Position> for PositionLine {
    fn from(p: Position) -> Self {
        let money = |m: Money| [m.day_mtm, m.trades_mtm, m.month_mtm, m.bought, m.sold, m.cost, m.value, m.exposure];
        let greeks = |g: Greeks| [g.delta, g.gamma, g.theta, g.vega];
        Self(p.contract, p.carried, p.bought, p.sold, p.average, p.in_doubt, p.money.map(money), p.greeks.map(greeks))
    }
}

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

pub struct Updates(Streaming<Update>);

impl Updates {
    /// `None` when the other side has stopped. `Err` holds the reason in words.
    pub async fn next(&mut self) -> Result<Option<Update>, String> {
        self.0.message().await.map_err(|e| crate::problem(&e))
    }
}

/// `Err` holds the reason in words.
pub async fn watch(channel: Connection) -> Result<Updates, String> {
    let mut client = LiveClient::new(channel).max_decoding_message_size(LARGEST);
    client.watch(wire::WatchRequest {}).await.map(|answer| Updates(answer.into_inner())).map_err(|e| crate::problem(&e))
}
