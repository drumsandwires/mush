use crate::transport::command::AudioCommand;
use crate::transport::update::EngineUpdate;
use tokio::sync::{broadcast, mpsc};

use crate::audio::display::list_hosts_and_devices;
use crate::audio::enumerate::enumerate_hosts_and_devices;
use crate::audio::types::{AudioDeviceError, AudioSystemInfo};
use std::path::Path;
use std::sync::RwLock;

/// The result of evaluating an Audio command.
/// Deliberately decoupled from any REPL or plugin response type —
/// each frontend maps this into its own output representation.
#[derive(Debug, PartialEq)]
pub enum AudioResponse {
    Output(String),
    Empty,
    Exit(String),
}

/// Audio command evaluator.
/// Pure domain logic — no string parsing, no clap, no shlex, no REPL types.
/// Each frontend (REPL, nushell plugin, GUI) calls methods directly.
pub struct AudioEngine {
    /// Refreshable cache of enumerated audio devices.
    /// None = unpopulated or invalidated; Some = ready.
    devices_cache: RwLock<Option<AudioSystemInfo>>,
    inbox: mpsc::Receiver<AudioCommand>,
    #[allow(dead_code)]
    outbox: broadcast::Sender<EngineUpdate>,
}

impl AudioEngine {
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
        mpsc::Sender<AudioCommand>,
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
        tracing::debug!("AudioEngine started");
        while let Some(cmd) = self.inbox.recv().await {
            tracing::debug!(?cmd, "AudioEngine received command");
            // TODO(#134 step 7): dispatch to handlers
            let _ = cmd;
        }
        tracing::debug!("AudioEngine inbox closed — shutting down");
    }

    /// Invalidates the devices cache so the next call to `devices()`
    /// re-enumerates from the OS. Call this before any command that
    /// may change the device topology (e.g. connect, disconnect).
    pub fn invalidate_devices_cache(&self) {
        *self.devices_cache.write().unwrap() = None;
    }

    /// Returns a formatted list of all available audio tasks.
    /// Frontends can call this for their own `help` command.
    pub fn help(&self) -> AudioResponse {
        AudioResponse::Output(format!("Audio commands: {}", "TBD"))
    }

    pub fn version(&self) -> AudioResponse {
        AudioResponse::Output("mash-audio-core v0.1.0".to_string())
    }

    /// Lists available audio devices.
    /// Uses the cache when populated; enumerates from OS on cache miss.
    pub fn devices(&self) -> AudioResponse {
        // fast path: cache hit
        {
            let read = self.devices_cache.read().unwrap();
            if let Some(ref info) = *read {
                return AudioResponse::Output(list_hosts_and_devices(info));
            }
        } // read lock dropped here before write below

        // slow path: cache miss — enumerate and populate
        let info = enumerate_hosts_and_devices().unwrap_or_else(|e: AudioDeviceError| {
            tracing::error!(error = %e, "device enumeration failed");
            AudioSystemInfo { hosts: vec![] }
        });
        let response = AudioResponse::Output(list_hosts_and_devices(&info));
        match self.devices_cache.write() {
            Ok(mut guard) => *guard = Some(info),
            Err(poisoned) => *poisoned.into_inner() = Some(info),
        }
        response
    }

    /// Refreshes the devices cache unconditionally, then returns the listing.
    /// Use this when you know the device topology may have changed.
    pub fn devices_refresh(&self) -> AudioResponse {
        self.invalidate_devices_cache();
        self.devices()
    }

    pub fn load(&self, path: &Path) -> AudioResponse {
        AudioResponse::Output(format!("TBD: Loading '{}'...", path.display()))
    }

    pub fn save(&self, path: &Path) -> AudioResponse {
        AudioResponse::Output(format!("TBD: Saving to '{}'...", path.display()))
    }

    pub fn play(&self) -> AudioResponse {
        AudioResponse::Output("TBD: Playing back...".to_string())
    }

    pub fn record(&self) -> AudioResponse {
        AudioResponse::Output("TBD: Recording...".to_string())
    }

    pub fn monitor(&self) -> AudioResponse {
        AudioResponse::Output("TBD: Monitoring...".to_string())
    }

    pub fn stop(&self) -> AudioResponse {
        AudioResponse::Output("TBD: Stopping...".to_string())
    }
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_help() {
        assert!(matches!(
            AudioEngine::new().help(),
            AudioResponse::Output(_)
        ));
    }

    #[test]
    fn test_version() {
        assert!(matches!(
            AudioEngine::new().version(),
            AudioResponse::Output(_)
        ));
    }

    #[test]
    fn test_devices_returns_output() {
        assert!(matches!(
            AudioEngine::new().devices(),
            AudioResponse::Output(_)
        ));
    }

    #[test]
    fn test_devices_refresh() {
        let engine = AudioEngine::new();
        let _ = engine.devices();
        assert!(matches!(engine.devices_refresh(), AudioResponse::Output(_)));
    }

    #[test]
    fn test_invalidate_then_devices() {
        let engine = AudioEngine::new();
        let _ = engine.devices();
        engine.invalidate_devices_cache();
        assert!(matches!(engine.devices(), AudioResponse::Output(_)));
    }

    #[test]
    fn test_play() {
        assert!(matches!(
            AudioEngine::new().play(),
            AudioResponse::Output(_)
        ));
    }

    #[test]
    fn test_stop() {
        assert!(matches!(
            AudioEngine::new().stop(),
            AudioResponse::Output(_)
        ));
    }

    #[test]
    fn test_load() {
        assert!(matches!(
            AudioEngine::new().load(Path::new("test.wav")),
            AudioResponse::Output(_)
        ));
    }
}
