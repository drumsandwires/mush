use tokio::sync::{broadcast, mpsc};
use tracing::debug;

use crate::transport::command::TransportCommand;
use crate::transport::update::EngineUpdate;

/// The Transport engine owns the clock, BPM, playhead, and timeline.
/// It is the single RT boundary in the system.
///
/// At MVP the clock and TransportState remain on the Conductor —
/// this struct defines the CSP interface that extraction (step 6) will populate.
pub struct TransportEngine {
    inbox: mpsc::Receiver<TransportCommand>,
    #[allow(dead_code)]
    outbox: broadcast::Sender<EngineUpdate>,
}

impl TransportEngine {
    /// Construct the engine and return the Conductor-side channel endpoints.
    pub fn create() -> (
        Self,
        mpsc::Sender<TransportCommand>,
        broadcast::Sender<EngineUpdate>,
    ) {
        let (cmd_tx, cmd_rx) = mpsc::channel(64);
        let (update_tx, _) = broadcast::channel(256);
        let engine = Self {
            inbox: cmd_rx,
            outbox: update_tx.clone(),
        };
        (engine, cmd_tx, update_tx)
    }

    /// CSP run loop — drains the inbox and dispatches to handlers.
    /// Populated during step 6 (Transport engine extraction).
    pub async fn run(mut self) {
        debug!("TransportEngine started");
        while let Some(cmd) = self.inbox.recv().await {
            debug!(?cmd, "TransportEngine received command");
            // TODO(#134 step 6): dispatch to handlers
            let _ = cmd;
        }
        debug!("TransportEngine inbox closed — shutting down");
    }
}

