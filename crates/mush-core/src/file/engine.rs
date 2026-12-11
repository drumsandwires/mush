use tokio::sync::{broadcast, mpsc};
use tracing::debug;

use crate::transport::command::FileCommand;
use crate::transport::update::EngineUpdate;

/// The File engine owns all format I/O — `.mid`, `.mudl`.
/// Neither the MIDI nor Audio engine touches the filesystem directly.
/// Load populates the timeline via a message to Transport.
/// Save receives a cloned timeline snapshot from Transport.
///
/// Populated during step 9 (#134).
pub struct FileEngine {
    inbox: mpsc::Receiver<FileCommand>,
    #[allow(dead_code)]
    outbox: broadcast::Sender<EngineUpdate>,
}

impl FileEngine {
    /// Construct the engine and return the Conductor-side channel endpoints.
    pub fn create() -> (
        Self,
        mpsc::Sender<FileCommand>,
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

    /// CSP run loop — populated during step 9 (File engine extraction).
    pub async fn run(mut self) {
        debug!("FileEngine started");
        while let Some(cmd) = self.inbox.recv().await {
            debug!(?cmd, "FileEngine received command");
            // TODO(#134 step 9): dispatch to load/save handlers
            let _ = cmd;
        }
        debug!("FileEngine inbox closed — shutting down");
    }
}

