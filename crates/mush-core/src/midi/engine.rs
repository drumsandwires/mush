use midir::MidiOutput as MidirOutput;
use std::path::Path;
use std::sync::{
    Arc, RwLock,
    atomic::{AtomicBool, Ordering},
};
use std::thread;

use crate::transport::command::MidiCommand;
use crate::transport::update::EngineUpdate;
use tokio::sync::{broadcast, mpsc};

use crate::midi::display::list_enumerated_devices;
use crate::midi::enumerate::enumerate_devices;
use crate::midi::output::MidiOutput;
use crate::midi::types::MidiPortInfo;
use crate::transport::diag::DiagEvent;
use crate::transport::rt::{RtQueue, RtSender};
use crate::transport::rt_priority;
use crate::transport::update::MidiUpdate;

/// The result of evaluating a MIDI command.
/// Deliberately decoupled from any REPL or plugin response type —
/// each frontend maps this into its own output representation.
#[derive(Debug, PartialEq)]
pub enum MidiResponse {
    Output(String),
    Empty,
    Exit(String),
}

/// MIDI command evaluator.
/// Pure domain logic — no string parsing, no clap, no shlex, no REPL types.
/// Each frontend (REPL, nushell plugin, GUI) calls methods directly.
pub struct MidiEngine {
    /// Refreshable cache of enumerated MIDI devices.
    /// None = unpopulated or invalidated; Some = ready to serve.
    devices_cache: RwLock<Option<Result<Vec<MidiPortInfo>, String>>>,
    inbox: mpsc::Receiver<MidiCommand>,
    #[allow(dead_code)]
    outbox: broadcast::Sender<EngineUpdate>,
}

impl MidiEngine {
    pub fn new() -> Self {
        let (_cmd_tx, cmd_rx) = mpsc::channel(64);
        let (update_tx, _) = broadcast::channel(256);
        Self {
            devices_cache: RwLock::new(None),
            inbox: cmd_rx,
            outbox: update_tx,
        }
    }
    /// Construct the CSP inbox/outbox and return the Conductor-side tx handles.
    /// The sync `new()` constructor remains for existing callers.
    pub fn create() -> (
        Self,
        mpsc::Sender<MidiCommand>,
        broadcast::Sender<EngineUpdate>,
    ) {
        let (cmd_tx, cmd_rx) = mpsc::channel(64);
        let (update_tx, _) = broadcast::channel(256);
        let engine = Self {
            devices_cache: RwLock::new(None),
            inbox: cmd_rx,
            outbox: update_tx.clone(),
        };
        (engine, cmd_tx, update_tx)
    }

    /// CSP run loop — populated during step 7.
    pub async fn run(mut self) {
        tracing::debug!("MidiEngine started");
        while let Some(cmd) = self.inbox.recv().await {
            tracing::debug!(?cmd, "MidiEngine received command");
            // TODO(#134 step 7): dispatch to handlers
            let _ = cmd;
        }
        tracing::debug!("MidiEngine inbox closed — shutting down");
    }

    /// Invalidates the devices cache so the next call to `devices()`
    /// re-enumerates from the OS. Call this before any command that
    /// may change the port topology (e.g. connect, disconnect).
    #[deprecated(note = "use list_midi_ports() directly — cache is being removed")]
    pub fn invalidate_devices_cache(&self) {
        *self.devices_cache.write().unwrap() = None;
    }

    /// Returns a formatted list of all available MIDI tasks.
    /// Frontends can call this for their own `help` command.
    pub fn help(&self) -> MidiResponse {
        MidiResponse::Output(format!("MIDI commands: {}", "TBD"))
    }

    pub fn version(&self) -> MidiResponse {
        MidiResponse::Output("mish-midi-core v0.1.0".to_string())
    }

    /// Lists available MIDI devices.
    /// Serves from cache when populated; enumerates from OS on cache miss.
    /// Refresh with `invalidate_devices_cache()` before calling if needed.
    pub fn devices(&self) -> MidiResponse {
        // fast path: cache hit
        {
            let read = self.devices_cache.read().unwrap();
            if let Some(ref cached) = *read {
                return Self::format_devices(cached);
            }
        } // read lock dropped here before write below

        // slow path: cache miss — enumerate and populate
        let result = enumerate_devices().map_err(|e| e.to_string());
        let response = Self::format_devices(&result);
        *self.devices_cache.write().unwrap() = Some(result);
        response
    }

    /// Refreshes the devices cache unconditionally, then returns the listing.
    /// Use this when you know the port topology may have changed.
    #[deprecated(note = "use list_midi_ports() directly — cache is being removed")]
    pub fn devices_refresh(&self) -> MidiResponse {
        #[allow(deprecated)]
        self.invalidate_devices_cache();
        self.devices()
    }

    pub fn play(&self) -> MidiResponse {
        MidiResponse::Output("TBD: Playing...".to_string())
    }

    pub fn stop(&self) -> MidiResponse {
        MidiResponse::Output("TBD: Stopped.".to_string())
    }

    pub fn load(&self, path: &Path) -> MidiResponse {
        MidiResponse::Output(format!("TBD: Loading '{}'...", path.display()))
    }

    pub fn save(&self, path: &Path) -> MidiResponse {
        MidiResponse::Output(format!("TBD: Saving to '{}'...", path.display()))
    }

    pub fn record(&self) -> MidiResponse {
        MidiResponse::Output("TBD: Recording...".to_string())
    }

    pub fn monitor(&self) -> MidiResponse {
        MidiResponse::Output("TBD: Monitoring...".to_string())
    }

    fn format_devices(result: &Result<Vec<MidiPortInfo>, String>) -> MidiResponse {
        match result {
            Err(e) => MidiResponse::Output(format!("error enumerating devices: {e}")),
            Ok(devices) => match list_enumerated_devices(devices) {
                Some(listing) => MidiResponse::Output(listing),
                None => MidiResponse::Output("no MIDI devices found".to_string()),
            },
        }
    }
}

impl Default for MidiEngine {
    fn default() -> Self {
        Self::new()
    }
}

// ── DesktopMidiOutput ────────────────────────────────────────────────────────

/// A MIDI output connection backed by midir.
///
/// Implements the `MidiOutput` trait so `MidiEngineRt` does not
/// depend directly on midir — a different backend (e.g. Web MIDI)
/// can be substituted without changing the RT engine.
pub struct DesktopMidiOutput {
    connection: midir::MidiOutputConnection,
}

impl DesktopMidiOutput {
    /// Open a connection to the first available MIDI output port.
    /// Returns `Err` if no ports are available or the connection fails.
    pub fn open_first_port() -> Result<Self, String> {
        let output = MidirOutput::new("mush-midi-out").map_err(|e| e.to_string())?;

        let ports = output.ports();

        if ports.is_empty() {
            return Err("no MIDI output ports available".into());
        }

        let port = &ports[0];
        let name = output.port_name(port).unwrap_or_else(|_| "unknown".into());

        let connection = output.connect(port, &name).map_err(|e| e.to_string())?;

        Ok(Self { connection })
    }

    /// Wrap an already-opened `midir::MidiOutputConnection`.
    ///
    /// Used by `open_midi_port_by_name` in `conductor.rs` which opens
    /// the connection itself and hands it in.
    pub fn from_connection(connection: midir::MidiOutputConnection) -> Self {
        Self { connection }
    }
}

impl MidiOutput for DesktopMidiOutput {
    /// Send raw MIDI bytes to the output port.
    /// Called from the MidiEngineRt thread — must not block.
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.connection.send(bytes).map_err(|e| e.to_string())
    }
}

// ── MidiEngineRt ─────────────────────────────────────────────────────────────

/// The real-time MIDI dispatch engine.
///
/// Runs on a dedicated high-priority thread.
/// Pops [u8; 3] messages from a lock-free queue filled by the
/// audio callback and sends them to the MIDI output.
///
/// Distinct from `MidiEngine` (the command evaluator):
///
///   MidiEngine   — called by shells and plugins, handles commands
///   MidiEngineRt — driven by the audio callback, dispatches bytes
pub struct MidiEngineRt;

impl MidiEngineRt {
    /// Spawn the RT MIDI dispatch thread.
    ///
    /// # Arguments
    /// - `output`    — MIDI output connection (e.g. `DesktopMidiOutput`)
    /// - `queue`     — lock-free queue filled by the audio callback
    /// - `status_tx` — sends `MidiUpdate` events to the `EngineMonitor`
    /// - `running`   — set to `false` to stop the thread cleanly
    ///
    /// # Returns
    /// A `JoinHandle` — keep it alive for the duration of the program.
    /// Dropping it detaches the thread; the `running` flag stops it.
    pub fn spawn<O: MidiOutput>(
        output: O,
        queue: RtQueue<[u8; 3]>,
        status_tx: RtSender<MidiUpdate>,
        diag_queue: RtQueue<DiagEvent>,
        running: Arc<AtomicBool>,
    ) -> thread::JoinHandle<()> {
        thread::Builder::new()
            .name("mush-midi-rt".into())
            .spawn(move || {
                rt_priority::elevate_current_thread();
                Self::run_loop(output, queue, status_tx, diag_queue, running);
            })
            .expect("failed to spawn MIDI RT thread")
    }

    fn run_loop<O: MidiOutput>(
        mut output: O,
        queue: RtQueue<[u8; 3]>,
        status_tx: RtSender<MidiUpdate>,
        diag_queue: RtQueue<DiagEvent>, // ← new
        running: Arc<AtomicBool>,
    ) {
        while running.load(Ordering::Acquire) {
            match queue.pop() {
                Some(bytes) => {
                    let status = bytes[0] & 0xF0;
                    let channel = bytes[0] & 0x0F;
                    let slice = if status == 0xC0 || status == 0xD0 {
                        &bytes[..2]
                    } else {
                        &bytes[..3]
                    };

                    if let Err(e) = output.send(slice) {
                        let _ = diag_queue.push(DiagEvent::MidiSendError);
                        let _ = status_tx.try_send(MidiUpdate::Error(e));
                        break;
                    }

                    if status_tx
                        .try_send(MidiUpdate::EventDispatched {
                            channel,
                            note: bytes[1],
                            vel: bytes[2],
                        })
                        .is_err()
                    {
                        let _ = diag_queue.push(DiagEvent::StatusChannelFull);
                    }
                }
                None => thread::yield_now(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(deprecated)]
    use super::*;

    #[test]
    fn test_help() {
        assert!(matches!(MidiEngine::new().help(), MidiResponse::Output(_)));
    }

    #[test]
    fn test_version() {
        assert!(matches!(
            MidiEngine::new().version(),
            MidiResponse::Output(_)
        ));
    }

    #[test]
    fn test_devices_returns_output() {
        // Content is hardware-dependent; assert only on shape.
        assert!(matches!(
            MidiEngine::new().devices(),
            MidiResponse::Output(_)
        ));
    }

    #[test]
    fn test_devices_refresh() {
        let engine = MidiEngine::new();
        let _ = engine.devices();
        assert!(matches!(engine.devices_refresh(), MidiResponse::Output(_)));
    }

    #[test]
    fn test_invalidate_then_devices() {
        let engine = MidiEngine::new();
        let _ = engine.devices();
        engine.invalidate_devices_cache();
        assert!(matches!(engine.devices(), MidiResponse::Output(_)));
    }

    #[test]
    fn test_play() {
        assert!(matches!(MidiEngine::new().play(), MidiResponse::Output(_)));
    }

    #[test]
    fn test_stop() {
        assert!(matches!(MidiEngine::new().stop(), MidiResponse::Output(_)));
    }

    #[test]
    fn test_load() {
        assert!(matches!(
            MidiEngine::new().load(Path::new("test.mid")),
            MidiResponse::Output(_)
        ));
    }
}
