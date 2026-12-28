use std::sync::Arc;

use chrono::DateTime;
use rmx_kernel::{Check, NodeStatus, State};
use tonic::transport::Channel;
use tonic::{Request, Response, Status};

mod wire {
    #![allow(clippy::all)]
    tonic::include_proto!("riskmatrix.node.v1");
}

use wire::node_client::NodeClient;
use wire::node_server::{Node, NodeServer};

pub type StatusSource = Arc<dyn Fn() -> NodeStatus + Send + Sync>;

pub struct NodeService(StatusSource);

pub fn server(status: StatusSource) -> NodeServer<NodeService> {
    NodeServer::new(NodeService(status))
}

#[tonic::async_trait]
impl Node for NodeService {
    async fn get_status(
        &self,
        _: Request<wire::GetStatusRequest>,
    ) -> Result<Response<wire::GetStatusResponse>, Status> {
        Ok(Response::new((self.0)().into()))
    }
}

/// `Err` holds the reason in words.
pub async fn ask_status(channel: Channel) -> Result<NodeStatus, String> {
    match NodeClient::new(channel).get_status(wire::GetStatusRequest {}).await {
        Ok(answer) => Ok(answer.into_inner().into()),
        Err(e) if e.code() == tonic::Code::Unavailable => Err("is not running".into()),
        Err(e) => Err(format!("does not answer: {}", e.message())),
    }
}

impl From<NodeStatus> for wire::GetStatusResponse {
    fn from(s: NodeStatus) -> Self {
        Self {
            role: s.role,
            version: s.version,
            started_at_unix: s.started_at.timestamp(),
            checks: s
                .checks
                .into_iter()
                .map(|c| wire::Check { name: c.name, state: to_wire(c.state) as i32, detail: c.detail })
                .collect(),
        }
    }
}

impl From<wire::GetStatusResponse> for NodeStatus {
    fn from(s: wire::GetStatusResponse) -> Self {
        Self {
            role: s.role,
            version: s.version,
            started_at: DateTime::from_timestamp(s.started_at_unix, 0).unwrap_or_default(),
            checks: s.checks.into_iter().map(|c| Check::new(c.name.clone(), from_wire(c.state()), c.detail)).collect(),
        }
    }
}

fn to_wire(s: State) -> wire::State {
    match s {
        State::Ok => wire::State::Ok,
        State::Waiting => wire::State::Waiting,
        State::Warning => wire::State::Warning,
        State::Failed => wire::State::Failed,
    }
}

/// A state this program does not know comes from a newer one and must not pass as good.
fn from_wire(s: wire::State) -> State {
    match s {
        wire::State::Ok => State::Ok,
        wire::State::Waiting => State::Waiting,
        wire::State::Warning => State::Warning,
        wire::State::Failed | wire::State::Unspecified => State::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{channel, listen};

    fn sample() -> NodeStatus {
        let checks = [State::Ok, State::Waiting, State::Warning, State::Failed]
            .into_iter()
            .map(|s| Check::new(s.word(), s, "detail"))
            .collect();
        NodeStatus {
            role: "core".into(),
            version: "1".into(),
            started_at: DateTime::from_timestamp(1_798_484_400, 0).unwrap(),
            checks,
        }
    }

    #[tokio::test]
    async fn the_status_arrives_unchanged_and_the_socket_has_one_owner() {
        let folder = std::env::temp_dir().join(format!("rmx-rpc-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("core.sock");
        std::fs::write(&socket, b"left behind by a killed program").unwrap();

        let incoming = listen(&socket).unwrap();
        tokio::spawn(
            tonic::transport::Server::builder().add_service(server(Arc::new(sample))).serve_with_incoming(incoming),
        );
        assert_eq!(ask_status(channel(socket.clone())).await, Ok(sample()));
        assert_eq!(listen(&socket).unwrap_err().kind(), std::io::ErrorKind::AddrInUse);
        assert_eq!(ask_status(channel(folder.join("web.sock"))).await, Err("is not running".into()));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
