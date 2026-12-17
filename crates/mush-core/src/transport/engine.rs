use std::sync::{Arc, RwLock};

use tokio::sync::{broadcast, mpsc};
use tracing::debug;

use crate::transport::clock::{Clock, ClockArgs};
use crate::transport::command::TransportCommand;
use crate::transport::diag::DiagEvent;
use crate::transport::rt::{RtQueue, RtSender};
use crate::transport::state::TransportState;
use crate::transport::timeline::{MidiPayload, TimelineEvent, extract_midi_payload};
use crate::transport::update::{AudioUpdate, EngineUpdate};

/// The Transport engine owns the clock, BPM, playhead, and timeline.
/// It is the single RT boundary in the system.
pub struct TransportEngine {
    // ── CSP channels ──────────────────────────────────────────────
    inbox: mpsc::Receiver<TransportCommand>,
    #[allow(dead_code)]
    outbox: broadcast::Sender<EngineUpdate>,

    // ── RT-shared state ───────────────────────────────────────────
    pub(crate) state: Arc<TransportState>,
    pub(crate) timeline: Arc<RwLock<Vec<TimelineEvent<MidiPayload>>>>,
    pub(crate) midi_queue: RtQueue<[u8; 3]>,
    pub(crate) diag_queue: RtQueue<DiagEvent>,
    pub(crate) dispatched_queue: RtQueue<[u8; 3]>,

    // ── Clock ─────────────────────────────────────────────────────
    audio_tx: mpsc::Sender<AudioUpdate>,
    sample_rate: u32,
    clock: Option<Clock>,
}

impl TransportEngine {
    /// Construct the engine and return the Conductor-side channel endpoints.
    pub fn create(
        state: Arc<TransportState>,
        timeline: Arc<RwLock<Vec<TimelineEvent<MidiPayload>>>>,
        midi_queue: RtQueue<[u8; 3]>,
        diag_queue: RtQueue<DiagEvent>,
        dispatched_queue: RtQueue<[u8; 3]>,
        audio_tx: mpsc::Sender<AudioUpdate>,
        sample_rate: u32,
    ) -> (
        Self,
        mpsc::Sender<TransportCommand>,
        broadcast::Sender<EngineUpdate>,
    ) {
        let (cmd_tx, cmd_rx) = mpsc::channel(64);
        let (update_tx, _) = broadcast::channel(256);

        let engine = Self {
            inbox: cmd_rx,
            outbox: update_tx.clone(),
            state,
            timeline,
            midi_queue,
            diag_queue,
            dispatched_queue,
            audio_tx,
            sample_rate,
            clock: None,
        };

        (engine, cmd_tx, update_tx)
    }

    /// CSP run loop — drains the inbox and dispatches to handlers.
    pub async fn run(mut self) {
        debug!("TransportEngine started");
        while let Some(cmd) = self.inbox.recv().await {
            debug!(?cmd, "TransportEngine received command");
            match cmd {
                TransportCommand::Play => self.start_clock(),
                TransportCommand::Stop => self.stop_clock(),
                TransportCommand::SetBpm(bpm) => self.state.set_bpm(bpm),
                TransportCommand::Seek(pos) => {
                    let tl = self.timeline.read().unwrap();
                    self.state.seek(pos, &*tl);
                }
            }
        }
        debug!("TransportEngine inbox closed — shutting down");
    }

    /// Start the master clock.
    pub(crate) fn start_clock(&mut self) {
        if self.clock.is_some() {
            debug!("Play received but clock already running — ignoring");
            return;
        }

        self.state.play();

        let args = ClockArgs {
            playhead: Arc::clone(&self.state.playhead),
            is_playing: Arc::clone(&self.state.is_playing),
            next_event_idx: Arc::clone(&self.state.next_event_idx),
            timeline: Arc::clone(&self.timeline),
            midi_queue: self.midi_queue.clone(),
            diag_queue: self.diag_queue.clone(),
            status_tx: RtSender::new(self.audio_tx.clone()),
            sample_rate: self.sample_rate,
            extract_midi: extract_midi_payload,
            host_name: self.state.config.audio_host(),
            device_name: self.state.config.audio_device(),
        };

        self.clock = Some(Clock::start(args));
        debug!(
            host   = ?self.state.config.audio_host(),
            device = ?self.state.config.audio_device(),
            "clock started",
        );
    }

    /// Stop the master clock.
    ///
    /// Dropping `Clock` triggers its RAII stop. Sets `is_playing`
    /// to false so the audio callback exits its dispatch loop cleanly
    /// before the stream is dropped.
    pub(crate) fn stop_clock(&mut self) {
        self.state.stop();
        self.clock = None;
        debug!("clock stopped");
    }

    #[cfg(test)]
    pub(crate) fn clock_is_running(&self) -> bool {
        self.clock.is_some()
    }

    // #[cfg(test)]
    // /// Current BPM.
    // pub(crate) fn bpm(&self) -> f64 {
    //     self.state.bpm()
    // }
}
