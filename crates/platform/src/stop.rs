//! One stop signal for everything in a program, usable from async tasks and from plain threads.

use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::watch;

#[derive(Debug, Clone)]
pub struct Stop(watch::Receiver<bool>);

#[derive(Debug)]
pub struct Stopper(watch::Sender<bool>);

pub fn channel() -> (Stopper, Stop) {
    let (tx, rx) = watch::channel(false);
    (Stopper(tx), Stop(rx))
}

impl Stopper {
    pub fn stop(&self) {
        self.0.send_replace(true);
    }
}

impl Stop {
    pub fn requested(&self) -> bool {
        *self.0.borrow()
    }

    pub async fn wait(mut self) {
        // an error means the stopper is gone, which is a stop too
        let _ = self.0.wait_for(|stopped| *stopped).await;
    }
}

/// Docker asks a container to stop with SIGTERM and kills it when nothing happens; Ctrl-C sends SIGINT.
pub fn on_signal() -> std::io::Result<Stop> {
    let mut term = signal(SignalKind::terminate())?;
    let mut int = signal(SignalKind::interrupt())?;
    let (stopper, stop) = channel();
    tokio::spawn(async move {
        tokio::select! {
            _ = term.recv() => {}
            _ = int.recv() => {}
        }
        tracing::info!("asked to stop");
        stopper.stop();
        // keep the sender: dropping it here would be harmless, holding it documents that nobody else can stop
        std::future::pending::<()>().await;
    });
    Ok(stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn every_copy_sees_the_stop() {
        let (stopper, stop) = channel();
        let copy = stop.clone();
        assert!(!stop.requested());
        stopper.stop();
        assert!(copy.requested());
        stop.wait().await;
    }
}
