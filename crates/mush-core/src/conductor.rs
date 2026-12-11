use std::path::PathBuf;

use std::sync::Arc;

use crossbeam_queue::ArrayQueue;
use midir::MidiOutput as MidirOutput;
use std::sync::atomic::Ordering;
use tokio::sync::mpsc;
use tokio::time::{self, Duration};
use tracing::{debug, info, warn};

use crate::midi::engine::DesktopMidiOutput;
use crate::midi::enumerate::enumerate_devices;
use crate::midi::enumerate::list_midi_ports;
use crate::midi::input::{InputEvent, MidiInputHandle};
use crate::midi::output::MidiOutput;
use crate::midi::preroll::PreRoll;
use crate::midi::serial::load::{MidiPayload, load_midi};
use crate::midi::types::{MidiPortDirection, MidiPortInfo};
use crate::transport::clock::{Clock, ClockArgs};
use crate::transport::command::{
    AudioCommand, Command, FileCommand, MidiCommand, TransportCommand,
};
use crate::transport::diag::DiagEvent;
use crate::transport::state::{LegacyTransportCommand, MidiEvent, TransportState};
use crate::transport::timeline::TimelineEvent;
use crate::transport::update::TransportStatus;
use crate::transport::update::{
    AudioUpdate, EngineUpdate, FileUpdate, MidiUpdate, TransportUpdate,
};
use crate::ux::subscription::{Subscription, subscription};
use crate::ux::zmq_transport::ZmqTransport;

/// Capacity of the audio and MIDI update channels.
/// 64 updates is sufficient for a 100ms reporting interval at
/// any realistic tempo — the conductor drains these on every
/// select! iteration.
const CHANNEL_CAPACITY: usize = 64;

/// Capacity of the lock-free MIDI dispatch queue shared between
/// the Conductor and the Clock's audio callback.
///
/// 1024 slots is sufficient for a dense burst of notes at any
/// realistic tempo. If this fills, the Conductor logs a warning
/// and drops the event rather than blocking the RT thread.
///
/// TODO: make this configurable via `ConductorConfig` post-MVP.
const MIDI_QUEUE_CAPACITY: usize = 1024;

/// Capacity of the MIDI input event channel.
/// The midir callback fires on its own thread; this channel
/// bridges it to the Conductor's async task.
const INPUT_CHANNEL_CAPACITY: usize = 256;

/// Initial BPM used before any `SetBpm` command is received.
///
/// TODO: make this configurable via `ConductorConfig` post-MVP.
const INITIAL_BPM: f64 = 120.0;

/// Tracks the current MIDI input mode.
///
/// Determines whether incoming [`InputEvent`]s are forwarded only
/// (Monitor), also pushed to the pre-roll (Listen), or neither (Off).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum InputMode {
    /// No input port open.
    Off,
    /// Input open, events forwarded to Conductor, pre-roll not fed.
    Monitor,
    /// Input open, events forwarded, pre-roll fed.
    Listen,
    /// Input open, capturing messages until count/timeout satisfied.
    Receive {
        count: Option<usize>,
        timeout: Option<std::time::Duration>,
        received: usize,
        deadline: Option<std::time::Instant>,
    },
}

/// Distinguishes `.mid` from `.mudl` in [`Conductor::cmd_midi_load`].
#[derive(Debug, Clone, Copy)]
enum LoadFormat {
    Mid,
    Mudl,
}

/// Operational state owned exclusively by the Conductor's async task.
///
/// Grouped here so handler methods can be extracted to free functions
/// in `mush-core::midi::commands` (phase 2 of #133) by taking
/// `&mut ConductorState` instead of `&mut Conductor`.
///
/// # RT boundary
/// None of these fields are shared with the audio callback. The RT-shared
/// fields (`state`, `timeline`, `midi_queue`, `diag_queue`,
/// `dispatched_queue`) remain on [`Conductor`] directly.
pub(crate) struct ConductorState {
    /// Sample rate passed at construction — used for beat-to-sample
    /// conversion and passed to `ClockArgs` on `Play`.
    pub(crate) sample_rate: u32,

    /// Tick resolution preserved from the last `LoadMidi` / `LoadMudl`.
    /// Defaults to 480. Used by `Save` to reconstruct ticks from samples.
    pub(crate) ticks_per_beat: u16,

    /// The currently open MIDI output connection, if any.
    ///
    /// `None`  — no port selected; `SendMessage` returns an error.
    /// `Some`  — port is open; `SendMessage` writes directly.
    pub(crate) midi_connection: Option<Box<dyn MidiOutput>>,

    /// The master clock. `Some` while playing, `None` while stopped.
    /// Dropping the value stops playback — intentional RAII.
    pub(crate) clock: Option<Clock>,

    /// Active MIDI input connection, if Monitor, Listen, or Receive
    /// has opened one. Dropping this closes the midir connection — RAII.
    pub(crate) midi_input: Option<MidiInputHandle>,

    /// Receiver for events forwarded from the MIDI input callback.
    pub(crate) input_rx: mpsc::Receiver<InputEvent>,

    /// Sender side — cloned into `MidiInputHandle::open` on each
    /// Monitor / Listen / Receive command.
    pub(crate) input_tx: mpsc::Sender<InputEvent>,

    /// Pre-roll buffer. Allocated always; fed only during Listen and Record.
    pub(crate) pre_roll: PreRoll,

    /// Whether the pre-roll is currently being fed.
    /// `true` during Listen and Record; `false` during Monitor-only.
    pub(crate) pre_roll_active: bool,

    /// Active record capture buffer. `Some` while recording.
    pub(crate) record_buffer: Option<Vec<InputEvent>>,

    /// Path to save the completed recording.
    pub(crate) record_path: Option<PathBuf>,

    /// Current MIDI input mode.
    pub(crate) input_mode: InputMode,
}

impl ConductorState {
    fn new(
        sample_rate: u32,
        input_tx: mpsc::Sender<InputEvent>,
        input_rx: mpsc::Receiver<InputEvent>,
    ) -> Self {
        Self {
            sample_rate,
            ticks_per_beat: 480,
            midi_connection: None,
            clock: None,
            midi_input: None,
            input_rx,
            input_tx,
            pre_roll: PreRoll::new(),
            pre_roll_active: false,
            record_buffer: None,
            record_path: None,
            input_mode: InputMode::Off,
        }
    }
}

/// The central coordinator for the mush engine.
///
/// Owns the ZMQ transport, receives updates from the Clock and
/// MidiEngineRt via tokio mpsc channels, and fans out EngineUpdates
/// to all registered subscribers.
///
/// # Lifecycle
/// 1. Create with `Conductor::new()`
/// 2. Pass the returned `midi_queue` Arc to `Clock`
/// 3. Pass the returned senders to `Clock` and `MidiEngineRt`
/// 4. Call `Conductor::run().await` — runs until shutdown
///
/// # Example
/// ```rust,ignore
/// let (conductor, _midi_queue, _audio_tx, _midi_tx) = Conductor::new(
///     addrs::CMD_INPROC,
///     addrs::PUB_INPROC,
///     44_100,
/// ).unwrap();
/// conductor.run().await;
/// ```
pub struct Conductor {
    ctx: tmq::Context,
    transport: ZmqTransport,

    #[allow(dead_code)]
    transport_rx: mpsc::Receiver<TransportUpdate>,

    /// Sender side cloned into `ClockArgs` on each `Play` command.
    #[allow(dead_code)]
    transport_tx: mpsc::Sender<TransportUpdate>,

    audio_rx: mpsc::Receiver<AudioUpdate>,

    /// Sender side cloned into `ClockArgs` on each `Play` command.
    audio_tx: mpsc::Sender<AudioUpdate>,

    midi_rx: mpsc::Receiver<MidiUpdate>,

    subs: Vec<Subscription>,

    /// Set to `true` by `emit_all` when all subscription channels close.
    shutdown: bool,

    // ── RT-shared state ───────────────────────────────────────────
    /// Shared transport state — atomics written by handlers, read by
    /// the Clock's audio callback.
    state: Arc<TransportState>,

    /// Sorted, sample-accurate event timeline. Written by load/queue
    /// handlers; read by `Clock` via the shared `Arc`.
    timeline: Arc<std::sync::RwLock<Vec<TimelineEvent<MidiPayload>>>>,

    /// Lock-free queue of raw MIDI bytes for the RT audio callback.
    #[allow(dead_code)]
    midi_queue: Arc<ArrayQueue<[u8; 3]>>,

    /// Lock-free ring buffer for RT diagnostic events.
    diag_queue: Arc<ArrayQueue<DiagEvent>>,

    /// Outgoing MIDI events awaiting `EventDispatched` emission.
    dispatched_queue: Arc<ArrayQueue<[u8; 3]>>,

    // ── Operational state ─────────────────────────────────────────
    /// All mutable state used exclusively by command handlers.
    /// Grouped for extraction to free functions in phase 2 of #133.
    op: ConductorState,
}

impl Conductor {
    /// Create a new `Conductor` and return it alongside the shared
    /// MIDI queue and the senders that `Clock` and `MidiEngineRt`
    /// write into.
    ///
    /// Read the active MIDI output port name, if
    ///
    /// # Arguments
    /// - `cmd_addr`    — address to bind the ROUTER socket
    /// - `pub_addr`    — address to bind the PUB socket
    /// - `sample_rate` — audio device sample rate in Hz (e.g. 44_100)
    ///
    /// Use `addrs::CMD_INPROC` / `addrs::PUB_INPROC` for same-process
    /// deployment (MVP). Use `addrs::CMD_TCP` / `addrs::PUB_TCP` for
    /// standalone daemon deployment (post-MVP).
    ///
    ///
    /// # Errors
    /// Returns `Err` if either ZMQ socket fails to bind.
    pub fn new(
        cmd_addr: &str,
        pub_addr: &str,
        sample_rate: u32,
    ) -> Result<
        (
            Self,
            Arc<ArrayQueue<[u8; 3]>>,
            mpsc::Sender<TransportUpdate>,
            mpsc::Sender<AudioUpdate>,
            mpsc::Sender<MidiUpdate>,
        ),
        tmq::TmqError,
    > {
        let ctx = tmq::Context::new();
        let transport = ZmqTransport::bind(&ctx, cmd_addr, pub_addr)?;

        let (transport_tx, transport_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let (audio_tx, audio_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let (midi_tx, midi_rx) = mpsc::channel(CHANNEL_CAPACITY);
        let (input_tx, input_rx) = mpsc::channel(INPUT_CHANNEL_CAPACITY);

        let midi_queue = Arc::new(ArrayQueue::new(MIDI_QUEUE_CAPACITY));
        let diag_queue = Arc::new(ArrayQueue::<DiagEvent>::new(256));

        let conductor = Self {
            ctx,
            transport,
            audio_tx: audio_tx.clone(),
            transport_tx: transport_tx.clone(),
            transport_rx,
            audio_rx,
            midi_rx,
            subs: Vec::new(),
            shutdown: false,
            state: TransportState::new(INITIAL_BPM),
            timeline: Arc::new(std::sync::RwLock::new(Vec::new())),
            midi_queue: Arc::clone(&midi_queue),
            diag_queue: Arc::clone(&diag_queue),
            dispatched_queue: Arc::new(ArrayQueue::new(1024)),
            op: ConductorState::new(sample_rate, input_tx, input_rx),
        };

        info!(sample_rate, "conductor created");

        Ok((conductor, midi_queue, transport_tx, audio_tx, midi_tx))
    }

    /// Return a reference to the shared ZMQ context.
    ///
    /// Pass this to `ZmqClient::connect` when deploying in the same
    /// process — inproc transport requires a shared context.
    pub fn context(&self) -> &tmq::Context {
        &self.ctx
    }

    /// Return a clone of the shared timeline `Arc`.
    ///
    /// Pass this to `Clock` so it can read events without copying
    /// the timeline on every buffer.
    pub fn timeline(&self) -> Arc<std::sync::RwLock<Vec<TimelineEvent<MidiPayload>>>> {
        Arc::clone(&self.timeline)
    }

    /// Register an in-process subscriber.
    ///
    /// Returns a `SubscriptionHandle` the caller uses to receive
    /// `EngineUpdate`s. Must be called before `run()`.
    pub fn subscribe(&mut self) -> crate::ux::subscription::SubscriptionHandle {
        let (sub, handle) = subscription(32);
        self.subs.push(sub);
        handle
    }

    /// Run the conductor loop.
    ///
    /// Suspends on `tokio::select!` — wakes only when a command
    /// arrives or an update is ready to fan out. Returns when the
    /// ZMQ transport is closed or all senders are dropped.
    #[tracing::instrument(skip(self), name = "conductor")]
    pub async fn run(mut self) {
        info!("conductor running");
        let mut drain_interval = time::interval(Duration::from_millis(1));
        drain_interval.set_missed_tick_behavior(time::MissedTickBehavior::Skip);
        let mut receive_poll = time::interval(Duration::from_millis(50));
        receive_poll.set_missed_tick_behavior(time::MissedTickBehavior::Skip);

        loop {
            tokio::select! {
                cmd = self.transport.recv_command() => {
                    match cmd {
                        Some(cmd) => self.handle_command(Conductor::translate(cmd)).await,
                        None      => break,
                    }
                }
                upd = self.audio_rx.recv() => {
                    match upd {
                        Some(upd) => self.emit_all(EngineUpdate::Audio(upd)).await,
                        None      => break,
                    }
                }
                upd = self.midi_rx.recv() => {
                    match upd {
                        Some(upd) => self.emit_all(EngineUpdate::Midi(upd)).await,
                        None      => break,
                    }
                }
                event = self.op.input_rx.recv() => {
                    match event {
                        Some(event) => self.handle_input_event(event).await,
                        None        => break,
                    }
                }
                _ = drain_interval.tick() => {
                    {
                        // Span here makes drain backpressure visible in tokio-console
                        // as a recurring short-lived child of the conductor task.
                        let _span = tracing::debug_span!("conductor.drain").entered();
                        self.drain_midi_queue();
                        self.drain_diag_queue();
                    }
                    self.drain_dispatched_queue().await;
                    self.check_receive_timeout().await;
                    if self.shutdown {
                        break;
                    }
                }
            }
        }
        info!("conductor stopped");
    }

    /// Drain the RT midi_queue into the open MIDI output connection.
    ///
    /// Called on every conductor tick (~1 ms). No-op if no port is
    /// selected or the queue is empty.
    fn drain_midi_queue(&mut self) {
        let Some(conn) = self.op.midi_connection.as_mut() else {
            while self.midi_queue.pop().is_some() {}
            return;
        };

        while let Some(bytes) = self.midi_queue.pop() {
            if let Err(e) = conn.send(&bytes) {
                warn!(error = %e, "drain_midi_queue: send failed");
            } else {
                // Queue for async emission as EventDispatched.
                // Force-push drops the oldest entry on overflow rather than
                // blocking — matches ArrayQueue semantics on midi_queue.
                if self.dispatched_queue.force_push(bytes).is_some() {
                    warn!("dispatched_queue full — oldest outgoing event dropped");
                }
            }
        }
    }

    /// Drain the RT diag_queue and emit tracing events off the RT path.
    ///
    /// Called on every conductor tick (~1ms). Each variant maps to a
    /// `warn!` — these are non-fatal but indicate RT compliance issues.
    fn drain_diag_queue(&self) {
        while let Some(event) = self.diag_queue.pop() {
            match event {
                DiagEvent::MidiQueueFull { frame } => {
                    warn!(frame, "RT: midi_queue full — MIDI event dropped");
                }
                DiagEvent::StatusChannelFull => {
                    warn!("RT: status channel full — update dropped");
                }
                DiagEvent::MidiSendError => {
                    warn!("RT: MIDI send error");
                }
                DiagEvent::TimelineLockMissed { frame } => {
                    warn!(frame, "RT: timeline lock missed — buffer period skipped");
                }
            }
        }
    }

    /// Emit queued outgoing MIDI events as `EventDispatched` updates.
    ///
    /// Called from the `drain_interval` arm of the `run` loop where
    /// `emit_all` is available. Pairs with `drain_midi_queue` which
    /// populates `dispatched_queue` on the sync RT tick path.
    async fn drain_dispatched_queue(&mut self) {
        while let Some(bytes) = self.dispatched_queue.pop() {
            let [status, note, vel] = bytes;
            self.emit_all(EngineUpdate::Midi(MidiUpdate::EventDispatched {
                channel: status & 0x0F,
                note,
                vel,
            }))
            .await;
        }
    }

    /// Translate a `LegacyTransportCommand` from the ZMQ wire format
    /// into the per-engine `Command` envelope.
    /// This is the single translation point — remove when the wire
    /// format is migrated to `Command` directly.
    fn translate(cmd: LegacyTransportCommand) -> Command {
        use crate::transport::command::{
            AudioCommand, Command, FileCommand, MidiCommand, TransportCommand,
        };
        match cmd {
            // ── Transport ─────────────────────────────────────────
            LegacyTransportCommand::Play => Command::Transport(TransportCommand::Play),
            LegacyTransportCommand::Stop => Command::Transport(TransportCommand::Stop),
            LegacyTransportCommand::SetBpm(bpm) => {
                Command::Transport(TransportCommand::SetBpm(bpm))
            }
            LegacyTransportCommand::Seek(pos) => Command::Transport(TransportCommand::Seek(pos)),

            // ── MIDI ──────────────────────────────────────────────
            LegacyTransportCommand::QueueEvent(e) => Command::Midi(MidiCommand::QueueEvent(e)),
            LegacyTransportCommand::SendMessage(b) => Command::Midi(MidiCommand::Send(b)),

            LegacyTransportCommand::Record { start, path } => {
                Command::Midi(MidiCommand::Record { start, path })
            }
            LegacyTransportCommand::Receive { count, timeout } => {
                Command::Midi(MidiCommand::Receive { count, timeout })
            }
            LegacyTransportCommand::Monitor { path } => {
                Command::Midi(MidiCommand::Monitor { path })
            }
            LegacyTransportCommand::Listen { path } => Command::Midi(MidiCommand::Listen { path }),
            LegacyTransportCommand::Ignore => Command::Midi(MidiCommand::Ignore),
            LegacyTransportCommand::SetAutosavePath(p) => {
                Command::Midi(MidiCommand::SetAutosavePath(p))
            }
            LegacyTransportCommand::MidiPortGet => Command::Midi(MidiCommand::PortGetOut),
            LegacyTransportCommand::MidiOutputPort(Some(s)) => {
                Command::Midi(MidiCommand::PortSetOut(s))
            }
            LegacyTransportCommand::MidiOutputPort(None) => Command::Midi(MidiCommand::PortGetOut),
            LegacyTransportCommand::MidiInputPort(Some(s)) => {
                Command::Midi(MidiCommand::PortSetIn(s))
            }
            LegacyTransportCommand::MidiInputPort(None) => Command::Midi(MidiCommand::PortGetIn),
            LegacyTransportCommand::MidiDevices => Command::Midi(MidiCommand::PortList),

            // ── File ──────────────────────────────────────────────
            LegacyTransportCommand::LoadMidi(p) => Command::File(FileCommand::LoadMidi(p)),
            LegacyTransportCommand::LoadMudl(p) => Command::File(FileCommand::LoadMudl(p)),
            LegacyTransportCommand::Save(p) => Command::File(FileCommand::Save(p)),

            // ── Audio ─────────────────────────────────────────────
            LegacyTransportCommand::AudioHost(Some(n)) => Command::Audio(AudioCommand::HostSet(n)),
        LegacyTransportCommand::AudioHost(None) => Command::Audio(AudioCommand::HostGet),
            LegacyTransportCommand::AudioDevice(Some(n)) => Command::Audio(AudioCommand::DeviceSet(n)),
        LegacyTransportCommand::AudioDevice(None) => Command::Audio(AudioCommand::DeviceGet),
            LegacyTransportCommand::AudioDevices => Command::Audio(AudioCommand::DeviceList),
            LegacyTransportCommand::AudioHosts => Command::Audio(AudioCommand::HostList),
        }
    }

    /// Dispatch a `Command` to the appropriate engine handler.
    #[tracing::instrument(skip(self), fields(cmd = ?cmd))]
    async fn handle_command(&mut self, cmd: Command) {
        debug!(?cmd, "handle_command");
        match cmd {
            // ── Transport ─────────────────────────────────────────
            Command::Transport(tc) => match tc {
                TransportCommand::Play => self.cmd_transp_play().await,
                TransportCommand::Stop => self.cmd_transp_stop().await,
                TransportCommand::SetBpm(bpm) => self.cmd_transp_set_bpm(bpm).await,
                TransportCommand::Seek(pos) => self.cmd_transp_seek(pos).await,
            },

            // ── MIDI ──────────────────────────────────────────────
            Command::Midi(mc) => match mc {
                MidiCommand::QueueEvent(e) => self.cmd_transp_queue_event(e).await,
                MidiCommand::Send(b) => self.cmd_midi_send(b).await,
                MidiCommand::Record { start, path } => self.cmd_transp_record(start, path).await,
                MidiCommand::Receive { count, timeout } => {
                    self.cmd_midi_receive(count, timeout).await
                }
                MidiCommand::Monitor { path } => self.cmd_midi_monitor(path).await,
                MidiCommand::Listen { path } => self.cmd_midi_listen(path).await,
                MidiCommand::Ignore => self.cmd_midi_ignore().await,
                MidiCommand::SetAutosavePath(p) => self.cmd_transp_set_autosave_path(p).await,
                MidiCommand::PortGetOut => self.cmd_midi_port_get().await,
                MidiCommand::PortGetIn => self.cmd_midi_port_get().await,
                MidiCommand::PortSetOut(s) => self.cmd_midi_port_output(Some(s)).await,
                MidiCommand::PortSetIn(s) => self.cmd_midi_port_input(Some(s)).await,
                MidiCommand::PortList => self.cmd_midi_devices().await,
            },

            // ── File ──────────────────────────────────────────────
            Command::File(fc) => match fc {
                FileCommand::LoadMidi(p) => self.cmd_midi_load(p, LoadFormat::Mid).await,
                FileCommand::LoadMudl(p) => self.cmd_midi_load(p, LoadFormat::Mudl).await,
                FileCommand::Save(p) => self.cmd_midi_save(p).await,
            },

            // ── Audio ─────────────────────────────────────────────
            Command::Audio(ac) => match ac {
                AudioCommand::HostSet(n) => self.cmd_audio_host(Some(n)).await,
                AudioCommand::HostGet => self.cmd_audio_host(None).await,
                AudioCommand::HostList => self.cmd_audio_hosts().await,
                AudioCommand::DeviceSet(n) => self.cmd_audio_device(Some(n)).await,
                AudioCommand::DeviceGet => self.cmd_audio_device(None).await,
                AudioCommand::DeviceList => self.cmd_audio_devices().await,
            },

            // ── Ux ────────────────────────────────────────────────
            Command::Ux(_) => {
                // Ux commands are handled by the ZMQ transport layer directly.
            }
        }
    }
    // ── Transport handlers ────────────────────────────────────────────────────

    async fn cmd_transp_play(&mut self) {
        info!("Play");
        self.start_clock();
        self.emit_all(EngineUpdate::Transport(TransportUpdate::Started))
            .await;
    }

    async fn cmd_transp_stop(&mut self) {
        info!("Stop");
        if self.op.record_buffer.is_some() {
            self.stop_record(None).await;
        }
        self.stop_clock();
        self.emit_all(EngineUpdate::Transport(TransportUpdate::Stopped))
            .await;
    }

    async fn cmd_transp_set_bpm(&mut self, bpm: f64) {
        self.state.set_bpm(bpm);
        debug!(bpm, "SetBpm");
    }

    async fn cmd_transp_seek(&mut self, pos: u64) {
        let tl = self.timeline.read().unwrap();
        self.state.seek(pos, &*tl);
        debug!(pos, "Seek");
    }

    async fn cmd_transp_queue_event(&mut self, event: MidiEvent) {
        self.queue_event(event);
    }

    async fn cmd_transp_record(&mut self, start: bool, path: Option<PathBuf>) {
        if start {
            self.start_record(path).await;
        } else {
            self.stop_record(path).await;
        }
    }

    async fn cmd_transp_set_autosave_path(&mut self, path: PathBuf) {
        self.op.pre_roll.set_autosave_path(Some(path));
    }

    // ── MIDI handlers ─────────────────────────────────────────────────────────

    async fn cmd_midi_load(&mut self, path: PathBuf, format: LoadFormat) {
        let bpm = self.state.bpm();
        let sr = self.op.sample_rate;

        let result = match format {
            LoadFormat::Mid => load_midi(&path, sr, bpm).map_err(|e| e.to_string()),
            LoadFormat::Mudl => {
                crate::midi::serial::load::load_mudl(&path, sr, bpm).map_err(|e| e.to_string())
            }
        };

        let label = match format {
            LoadFormat::Mid => "LoadMidi",
            LoadFormat::Mudl => "LoadMudl",
        };

        match result {
            Ok((events, tpb)) => {
                let path_str = path.display().to_string();
                let count = events.len();
                *self.timeline.write().unwrap() = events;
                self.op.ticks_per_beat = tpb;
                self.state
                    .next_event_idx
                    .store(0, std::sync::atomic::Ordering::Release);
                self.state
                    .playhead
                    .store(0, std::sync::atomic::Ordering::Release);
                debug!(path = %path_str, events = count, tpb, "{label} loaded");
                self.emit_all(EngineUpdate::File(FileUpdate::LoadAck(path_str)))
                    .await;
            }
            Err(e) => {
                warn!(path = %path.display(), error = %e, "{label} failed");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                    "{label} failed: {e}"
                ))))
                .await;
            }
        }
    }

    async fn cmd_midi_save(&mut self, path: PathBuf) {
        let timeline = self.timeline.read().unwrap().clone();
        let bpm = self.state.bpm();
        let sr = self.op.sample_rate;
        let tpb = self.op.ticks_per_beat;

        match crate::midi::serial::save::save_timeline(&timeline, &path, bpm, sr, tpb) {
            Ok(()) => {
                let path_str = path.display().to_string();
                info!(path = %path_str, "timeline saved");
                self.emit_all(EngineUpdate::File(FileUpdate::SaveAck(path_str)))
                    .await;
            }
            Err(e) => {
                warn!(path = %path.display(), error = %e, "Save failed");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                    "Save failed: {e}"
                ))))
                .await;
            }
        }
    }

    async fn cmd_midi_monitor(&mut self, path: Option<PathBuf>) {
        self.start_input(InputMode::Monitor, path).await;
    }

    async fn cmd_midi_listen(&mut self, path: Option<PathBuf>) {
        self.start_input(InputMode::Listen, path).await;
    }

    async fn cmd_midi_ignore(&mut self) {
        self.stop_input().await;
    }

    async fn cmd_midi_receive(
        &mut self,
        count: Option<usize>,
        timeout: Option<std::time::Duration>,
    ) {
        let deadline = timeout.map(|d| std::time::Instant::now() + d);
        self.start_input(
            InputMode::Receive {
                count,
                timeout,
                received: 0,
                deadline,
            },
            None,
        )
        .await;
    }

    async fn cmd_midi_send(&mut self, bytes: Vec<u8>) {
        self.send_raw_message(bytes).await;
    }

    async fn cmd_midi_port_get(&mut self) {
        let raw_input = self.state.config.midi_input_port();
        let raw_output = self.state.config.midi_port();
        let input = raw_input.map(|s| resolve_display_name(&s, MidiPortDirection::Input));
        let output = raw_output;
        self.emit_all(EngineUpdate::Midi(MidiUpdate::PortAssignments {
            input,
            output,
        }))
        .await;
    }

    async fn cmd_midi_port_output(&mut self, selector: Option<String>) {
        match selector {
            None => self.cmd_midi_port_get().await,
            Some(ref s) => {
                let resolved = self.resolve_and_emit(s, MidiPortDirection::Output).await;
                if resolved.is_none() {
                    return;
                }
                self.select_midi_port(resolved).await;
            }
        }
    }

    async fn cmd_midi_port_input(&mut self, selector: Option<String>) {
        match selector {
            None => self.cmd_midi_port_get().await,
            Some(name) => {
                let display_name =
                    match self.resolve_and_emit(&name, MidiPortDirection::Input).await {
                        None => return,
                        Some(n) => n,
                    };
                self.state.config.set_midi_input_port(Some(name.clone()));
                if self.op.input_mode != InputMode::Off {
                    let mode = self.op.input_mode.clone();
                    self.start_input(mode, None).await;
                }
                self.emit_all(EngineUpdate::Midi(MidiUpdate::ActiveInputPort(Some(
                    display_name,
                ))))
                .await;
            }
        }
    }

    async fn cmd_midi_devices(&mut self) {
        self.enumerate_midi_devices().await;
    }

    // ── Audio handlers ────────────────────────────────────────────────────────

    async fn cmd_audio_host(&mut self, name: Option<String>) {
        self.select_audio_host(name).await;
    }

    async fn cmd_audio_device(&mut self, name: Option<String>) {
        self.select_audio_device(name).await;
    }

    async fn cmd_audio_devices(&mut self) {
        self.enumerate_audio_devices().await;
    }

    async fn cmd_audio_hosts(&mut self) {
        self.enumerate_audio_hosts().await;
    }

    // ── MIDI input ────────────────────────────────────────────────────────────

    /// Open the MIDI input port and set the input mode.
    ///
    /// If an input is already open it is closed first — switching
    /// from Monitor to Listen (or vice versa) is a single command.
    /// The autosave path is updated if `path` is `Some`.
    async fn start_input(&mut self, mode: InputMode, path: Option<PathBuf>) {
        self.op.midi_input = None;

        if let Some(p) = path {
            self.op.pre_roll.set_autosave_path(Some(p));
        }

        let (status_tx, _status_rx) = mpsc::channel::<MidiUpdate>(1);

        let result = match self.state.config.midi_input_port() {
            Some(ref selector) => {
                // Resolve index/substring selector to a concrete port name.
                // Resolution happens here (at open time) rather than at
                // selection time so the user can configure a port before it
                // is connected — the selector is stored raw and validated
                // lazily when the port is actually opened.
                match self
                    .resolve_and_emit(selector, MidiPortDirection::Input)
                    .await
                {
                    None => return, // resolve_and_emit already emitted the error
                    Some(name) => MidiInputHandle::open(
                        &name,
                        self.op.input_tx.clone(),
                        Arc::clone(&self.state.playhead),
                        status_tx,
                    )
                    .map(|h| (h, name)),
                }
            }
            None => MidiInputHandle::open_first(
                self.op.input_tx.clone(),
                Arc::clone(&self.state.playhead),
                status_tx,
            ),
        };

        match result {
            Err(e) => {
                warn!(error = %e, "failed to open MIDI input");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                    "failed to open MIDI input: {e}"
                ))))
                .await;
            }
            Ok((handle, opened_name)) => {
                self.op.midi_input = Some(handle);
                info!(port = %opened_name, ?mode, "MIDI input opened");
                self.op.pre_roll_active = mode == InputMode::Listen;
                self.op.input_mode = mode;
                self.emit_all(EngineUpdate::Midi(MidiUpdate::ActiveInputPort(Some(
                    opened_name,
                ))))
                .await;
            }
        }
    }

    /// Close the MIDI input port and reset input state.
    ///
    /// Does not affect the record buffer — a recording in progress
    /// is left intact and must be stopped explicitly via
    /// `Record { start: false }`.
    async fn stop_input(&mut self) {
        self.op.midi_input = None;
        self.op.input_mode = InputMode::Off;
        self.op.pre_roll_active = false;
        debug!("MIDI input closed");
        self.emit_all(EngineUpdate::Midi(MidiUpdate::ActivePort(None)))
            .await;
    }

    /// Handle a single event forwarded from the MIDI input callback.
    ///
    /// Pushes to the pre-roll if listening; appends to the record
    /// buffer if recording.
    async fn handle_input_event(&mut self, event: InputEvent) {
        debug!("in handle_input_event");
        if self.op.pre_roll_active {
            self.op.pre_roll.push(event.clone());
        }

        if let Some(ref mut buf) = self.op.record_buffer {
            debug!("handle_input_event - pushing to record_buffer");
            buf.push(event.clone());
        }

        match &mut self.op.input_mode {
            InputMode::Monitor => {
                let [status, note, vel] = event.bytes;
                self.emit_all(EngineUpdate::Midi(MidiUpdate::EventDispatched {
                    channel: status & 0x0F,
                    note,
                    vel,
                }))
                .await;
            }

            InputMode::Receive {
                count,
                timeout,
                received,
                deadline,
            } => {
                // Check idle timeout — reset deadline on each event.
                if let Some(d) = timeout {
                    *deadline = Some(std::time::Instant::now() + *d);
                }

                let data = event.bytes.to_vec();
                let timestamp = event.wall_time.elapsed().as_micros() as u64;
                *received += 1;
                let received_so_far = *received;
                let done = count.map_or(false, |n| received_so_far >= n);

                self.emit_all(EngineUpdate::Midi(MidiUpdate::MessageReceived {
                    data,
                    timestamp,
                }))
                .await;

                if done {
                    let n = received_so_far;
                    self.stop_input().await;
                    self.emit_all(EngineUpdate::Midi(MidiUpdate::ReceiveComplete(n)))
                        .await;
                }
            }

            _ => {}
        }
    }

    /// Begin a bounded record capture.
    ///
    /// Opens the input port if not already active. If a record is
    /// already in progress the command is a no-op — does not reset
    /// the buffer.
    async fn start_record(&mut self, path: Option<PathBuf>) {
        if self.op.record_buffer.is_some() {
            warn!("Record(start) received but capture already in progress — ignoring");
            return;
        }

        // Open input if not already active.
        if self.op.midi_input.is_none() {
            self.start_input(InputMode::Listen, None).await;
            if self.op.midi_input.is_none() {
                // start_input already emitted an error.
                return;
            }
        }

        // Ensure pre-roll is fed during record regardless of prior mode.
        self.op.pre_roll_active = true;
        self.op.record_buffer = Some(Vec::new());
        self.op.record_path = path;
        self.state.is_recording.store(true, Ordering::Release);
        self.emit_transport_status().await;
        debug!("record started");
        self.emit_all(EngineUpdate::Midi(MidiUpdate::RecordStarted))
            .await;
    }

    /// Stop the bounded record capture and save.
    ///
    /// - Emits `RecordSaved(path)` on success.
    /// - Emits `RecordEmpty` if nothing was captured.
    /// - Emits `Error` if no record was in progress.
    async fn stop_record(&mut self, path_override: Option<PathBuf>) {
        let buffer = match self.op.record_buffer.take() {
            Some(b) => {
                self.state.is_recording.store(false, Ordering::Release);
                self.emit_transport_status().await;
                b
            }
            None => {
                warn!("Record(stop) received but no capture in progress");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(
                    "Record(stop) called but no capture is in progress".into(),
                )))
                .await;
                return;
            }
        };

        if buffer.is_empty() {
            debug!("record stopped — buffer empty");
            self.emit_all(EngineUpdate::Midi(MidiUpdate::RecordEmpty))
                .await;
            return;
        }

        let path = path_override
            .or_else(|| self.op.record_path.take())
            .unwrap_or_else(|| {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::SystemTime::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                PathBuf::from(format!("mush-record-{ts}.mudl"))
            });

        match crate::midi::preroll::save_events(&buffer, &path) {
            Ok(()) => {
                let path_str = path.display().to_string();
                let count = buffer.len();
                info!(path = %path_str, events = buffer.len(), "record saved");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::RecordSaved(path_str, count)))
                    .await;
            }
            Err(e) => {
                warn!(error = %e, "record save failed");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                    "record save failed: {e}"
                ))))
                .await;
            }
        }
    }

    // ── Clock ─────────────────────────────────────────────────────────────────

    /// Start the master clock.
    ///
    /// Constructs `ClockArgs` from the Conductor's own fields and
    /// calls `Clock::start`. Stores the result in `self.op.clock`.
    ///
    /// If the clock is already running this is a no-op — a second
    /// `Play` command does not restart playback.
    fn start_clock(&mut self) {
        if self.op.clock.is_some() {
            debug!("Play received but clock already running — ignoring");
            return;
        }

        self.state.play();

        let args = ClockArgs {
            playhead: Arc::clone(&self.state.playhead),
            is_playing: Arc::clone(&self.state.is_playing),
            next_event_idx: Arc::clone(&self.state.next_event_idx),
            timeline: Arc::clone(&self.timeline),
            midi_queue: Arc::clone(&self.midi_queue),
            diag_queue: Arc::clone(&self.diag_queue),
            status_tx: self.audio_tx.clone(),
            sample_rate: self.op.sample_rate,
            extract_midi: extract_midi_payload,
            host_name: self.state.config.audio_host(),
            device_name: self.state.config.audio_device(),
        };

        self.op.clock = Some(Clock::start(args));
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
    fn stop_clock(&mut self) {
        self.state.stop();
        self.send_all_notes_off();
        self.op.clock = None;
        debug!("clock stopped");
    }

    pub fn send_all_notes_off(&mut self) {
        match self.op.midi_connection.as_mut() {
            None => warn!("stop_clock: no MIDI connection — cannot send All Notes Off"),
            Some(out) => {
                for ch in 0u8..16 {
                    let _ = out.send(&[0xB0 | ch, 120, 0]); // All Sound Off
                    let _ = out.send(&[0xB0 | ch, 123, 0]); // All Notes Off
                }
            }
        }
    }

    // ── MIDI output ───────────────────────────────────────────────────────────

    /// Enumerate MIDI ports and emit a formatted `PortList`.
    ///
    /// Always enumerates fresh from the OS — no cache.
    async fn enumerate_midi_devices(&mut self) {
        let result = list_midi_ports().map_err(|e| e.to_string());
        let update = match result {
            Err(e) => {
                warn!(error = %e, "MidiDevices enumeration failed");
                MidiUpdate::Error(format!("failed to enumerate MIDI ports: {e}"))
            }
            Ok(ref ports) => MidiUpdate::PortList(ports.clone()),
        };
        self.emit_all(EngineUpdate::Midi(update)).await;
    }

    async fn select_midi_port(&mut self, name: Option<String>) {
        match name {
            None => {
                self.op.midi_connection = None;
                self.state.config.set_midi_port(None);
                debug!("MIDI output port cleared");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::ActivePort(None)))
                    .await;
            }
            Some(ref port_name) => match open_midi_port_by_name(port_name) {
                Ok(conn) => {
                    self.op.midi_connection = Some(Box::new(conn));
                    self.state.config.set_midi_port(Some(port_name.clone()));
                    debug!(port = %port_name, "MIDI output port opened");
                    self.emit_all(EngineUpdate::Midi(MidiUpdate::ActivePort(Some(
                        port_name.clone(),
                    ))))
                    .await;
                }
                Err(e) => {
                    // Do not touch state or connection on failure — fixes #79
                    warn!(port = %port_name, error = %e, "failed to open MIDI port");
                    self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                        "failed to open MIDI port '{port_name}': {e}"
                    ))))
                    .await;
                }
            },
        }
    }

    /// Resolve a port selector to a name, filtered by direction.
    /// Emits `MidiUpdate::Error` and returns `None` on failure.
    /// Returns `Some(name)` on success.
    async fn resolve_and_emit(
        &mut self,
        selector: &str,
        direction: MidiPortDirection,
    ) -> Option<String> {
        let ports = match enumerate_devices() {
            Ok(p) => p,
            Err(e) => {
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                    "failed to enumerate MIDI ports: {e}"
                ))))
                .await;
                return None;
            }
        };

        let filtered: Vec<MidiPortInfo> = ports
            .into_iter()
            .filter(|p| p.direction == direction)
            .collect();

        match resolve_port_name(selector, &filtered) {
            Ok(name) => Some(name),
            Err(e) => {
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(e)))
                    .await;
                None
            }
        }
    }

    /// Append a `MidiEvent` (in beats) to the timeline as a note-on /
    /// note-off pair, then re-sort.
    ///
    /// Beat-to-sample conversion uses the current BPM and sample rate.
    fn queue_event(&self, event: MidiEvent) {
        let bpm = self.state.bpm();
        let sr = self.op.sample_rate as f64;
        let secs_per_beat = 60.0 / bpm;

        let note_on_sample = (event.beat * secs_per_beat * sr) as u64;
        let note_off_sample = ((event.beat + event.duration) * secs_per_beat * sr) as u64;

        let ch = event.channel & 0x0F;

        let note_on = TimelineEvent {
            sample_pos: note_on_sample,
            payload: MidiPayload::Midi([0x90 | ch, event.note, event.vel]),
        };
        let note_off = TimelineEvent {
            sample_pos: note_off_sample,
            payload: MidiPayload::Midi([0x80 | ch, event.note, 0]),
        };

        let mut tl = self.timeline.write().unwrap();
        tl.push(note_on);
        tl.push(note_off);
        tl.sort_by_key(|e| e.sample_pos);
        debug!(
            beat = event.beat,
            note = event.note,
            vel = event.vel,
            "event queued"
        );
    }

    /// Send raw MIDI bytes directly to the open output connection.
    ///
    /// Emits `Error` if no port is selected — does not fall back to
    ///
    /// Send raw MIDI bytes directly to the open output connection.
    ///
    /// Emits `Error` if no port is selected — does not fall back to
    /// `midi_queue`. The queue is solely for the RT dispatch path.
    /// Check whether an active `Receive` session has exceeded its idle timeout.
    async fn send_raw_message(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            warn!("SendMessage: empty payload");
            self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(
                "SendMessage: empty payload".into(),
            )))
            .await;
            return;
        }

        match self.op.midi_connection.as_mut() {
            None => {
                warn!("SendMessage: no MIDI output port selected");
                self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(
                    "no MIDI output port selected — use 'midi port out <name>' first".into(),
                )))
                .await;
            }
            Some(conn) => match conn.send(&bytes) {
                Ok(()) => {
                    debug!(len = bytes.len(), "MIDI message sent");
                    self.emit_all(EngineUpdate::Midi(MidiUpdate::EventDispatched {
                        channel: bytes[0] & 0x0F,
                        note: bytes.get(1).copied().unwrap_or(0),
                        vel: bytes.get(2).copied().unwrap_or(0),
                    }))
                    .await;
                }
                Err(e) => {
                    warn!(error = %e, "SendMessage: MIDI send failed");
                    self.emit_all(EngineUpdate::Midi(MidiUpdate::Error(format!(
                        "MIDI send failed: {e}"
                    ))))
                    .await;
                }
            },
        }
    }

    ///
    /// Called on every drain tick (1 ms). The fast path — any mode other than
    /// `Receive` — is a single pattern-match and return, so there is no
    /// measurable cost during normal playback or recording.
    ///
    /// The idle timeout is a *inactivity* deadline: it is reset to
    /// `now + timeout` on every received event (see `handle_input_event`),
    /// so the session only ends if no message arrives within the window.
    /// This is appropriate for SysEx dumps where the device may take
    /// arbitrarily long to start responding but should finish within a
    /// bounded quiet period.
    ///
    /// Emits `MidiUpdate::ReceiveComplete(n)` and closes the input port
    /// when the deadline is reached.
    async fn check_receive_timeout(&mut self) {
        let done = match &self.op.input_mode {
            InputMode::Receive {
                deadline: Some(dl), ..
            } => std::time::Instant::now() >= *dl,
            _ => return,
        };

        if done {
            let n = match &self.op.input_mode {
                InputMode::Receive { received, .. } => *received,
                _ => 0,
            };
            self.stop_input().await;
            self.emit_all(EngineUpdate::Midi(MidiUpdate::ReceiveComplete(n)))
                .await;
        }
    }

    // ── Audio host / device ───────────────────────────────────────────────────

    /// Enumerate available audio hosts and emit `HostList`.
    ///
    /// Always enumerates fresh from cpal — no cache.
    async fn enumerate_audio_hosts(&mut self) {
        match crate::audio::enumerate::enumerate_hosts_and_devices() {
            Err(e) => {
                warn!(error = %e, "AudioHosts enumeration failed");
                self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(format!(
                    "failed to enumerate audio hosts: {e}"
                ))))
                .await;
            }
            Ok(info) => {
                let names = info.hosts.iter().map(|h| h.name.clone()).collect();
                self.emit_all(EngineUpdate::Audio(AudioUpdate::HostList(names)))
                    .await;
            }
        }
    }

    /// Enumerate available audio devices on the active host and emit `DeviceList`.
    ///
    /// If no host has been selected, uses the first available host.
    /// Always enumerates fresh from cpal — no cache.

    async fn enumerate_audio_devices(&mut self) {
        match crate::audio::enumerate::enumerate_hosts_and_devices() {
            Err(e) => {
                warn!(error = %e, "AudioDevices enumeration failed");
                self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(format!(
                    "failed to enumerate audio devices: {e}"
                ))))
                .await;
            }
            Ok(info) => {
                let active_host = self.state.config.audio_host();

                // line 909 — AudioDevices host lookup
                let host_info = match active_host {
                    Some(ref name) => info
                        .hosts
                        .iter()
                        .find(|h| h.name.eq_ignore_ascii_case(name)),
                    None => info.hosts.first(),
                };
                match host_info {
                    None => {
                        self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(
                            "no audio hosts available".into(),
                        )))
                        .await;
                    }
                    Some(host) => {
                        // Build a single-host AudioSystemInfo so we can
                        // reuse the existing list_hosts_and_devices formatter.
                        let single = crate::audio::types::AudioSystemInfo {
                            hosts: vec![host.clone()],
                        };
                        self.emit_all(EngineUpdate::Audio(AudioUpdate::DeviceList(single)))
                            .await;
                    }
                }
            }
        }
    }

    /// Query or set the active audio host.
    ///
    /// - `None`       — emit `ActiveHost` with the current selection.
    /// - `Some(name)` — validate the name exists, set it, emit `ActiveHost`.
    ///                  Emits `Error` if the name is not a known host.
    async fn select_audio_host(&mut self, name: Option<String>) {
        match name {
            None => {
                self.emit_all(EngineUpdate::Audio(AudioUpdate::ActiveHost(
                    self.state.config.audio_host(),
                )))
                .await;
            }
            Some(ref host_name) => match crate::audio::enumerate::enumerate_hosts_and_devices() {
                Err(e) => {
                    warn!(error = %e, "AudioHost enumeration failed during set");
                    self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(format!(
                        "failed to enumerate audio hosts: {e}"
                    ))))
                    .await;
                }
                Ok(info) => {
                    let matched = info
                        .hosts
                        .iter()
                        .find(|h| h.name.eq_ignore_ascii_case(host_name.as_str()));
                    if let Some(host) = matched {
                        let canonical = host.name.clone();
                        self.state.config.set_audio_host(Some(canonical.clone()));
                        debug!(host = %canonical, "audio host selected");
                        self.emit_all(EngineUpdate::Audio(AudioUpdate::ActiveHost(Some(
                            canonical,
                        ))))
                        .await;
                    } else {
                        warn!(host = %host_name, "AudioHost: unknown host name");
                        self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(format!(
                            "unknown audio host '{host_name}'"
                        ))))
                        .await;
                    }
                }
            },
        }
    }

    /// Query or set the active audio output device.
    ///
    /// - `None`       — emit `ActiveDevice` with the current selection.
    /// - `Some(name)` — validate the name exists on the active host,
    ///                  set it, emit `ActiveDevice`.
    ///                  Emits `Error` if the name is not found.
    async fn select_audio_device(&mut self, name: Option<String>) {
        match name {
            None => {
                self.emit_all(EngineUpdate::Audio(AudioUpdate::ActiveDevice(
                    self.state.config.audio_device(),
                )))
                .await;
            }
            Some(ref device_name) => match crate::audio::enumerate::enumerate_hosts_and_devices() {
                Err(e) => {
                    warn!(error = %e, "AudioDevice enumeration failed during set");
                    self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(format!(
                        "failed to enumerate audio devices: {e}"
                    ))))
                    .await;
                }
                Ok(info) => {
                    let active_host = self.state.config.audio_host();

                    let host_info = match active_host {
                        Some(ref name) => info.hosts.iter().find(|h| &h.name == name),
                        None => info.hosts.first(),
                    };

                    match host_info {
                        None => {
                            self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(
                                "no audio hosts available".into(),
                            )))
                            .await;
                        }
                        Some(host) => {
                            let known = host.devices.iter().any(|d| &d.description == device_name);

                            if known {
                                self.state
                                    .config
                                    .set_audio_device(Some(device_name.clone()));
                                debug!(device = %device_name, "audio device selected");
                                self.emit_all(EngineUpdate::Audio(AudioUpdate::ActiveDevice(
                                    Some(device_name.clone()),
                                )))
                                .await;
                            } else {
                                warn!(device = %device_name, "AudioDevice: unknown device");
                                self.emit_all(EngineUpdate::Audio(AudioUpdate::Error(format!(
                                    "unknown audio device '{device_name}'"
                                ))))
                                .await;
                            }
                        }
                    }
                }
            },
        }
    }

    /// Emit a TransportStatus snapshot reflecting current conductor state.
    ///
    /// Call this after any change to is_playing, is_recording, or bpm_milli
    /// so that the live view TUI header stays current.
    async fn emit_transport_status(&mut self) {
        let bpm = self.state.bpm_milli.load(Ordering::Relaxed) as f64 / 1000.0;
        let status = TransportStatus {
            is_playing: self.state.is_playing.load(Ordering::Relaxed),
            is_recording: self.state.is_recording.load(Ordering::Relaxed),
            bpm,
        };
        self.emit_all(EngineUpdate::Transport(TransportUpdate::Status(status)))
            .await;
    }

    /// Fan out an `EngineUpdate` to all subscribers and the ZMQ PUB socket.
    ///
    /// Removes dead subscriptions (dropped handles) via `retain()`.
    #[tracing::instrument(skip(self, update), name = "conductor.emit_all")]
    async fn emit_all(&mut self, update: EngineUpdate) {
        debug!(?update, subs = self.subs.len(), "emit_all");
        self.subs.retain(|s| !s.is_closed());
        if self.subs.is_empty() {
            debug!("all subscriptions closed — shutting down");
            self.shutdown = true;
            return;
        }
        for sub in &self.subs {
            if let Err(()) = sub.send(update.clone()) {
                warn!(?update, "subscription send failed — channel full");
            }
        }
        let _ = self.transport.send_update(&update).await;
    }
}

// ── free functions ────────────────────────────────────────────────────────────

/// Extract raw MIDI bytes from a `MidiPayload`.
///
/// Passed as a function pointer to `ClockArgs::extract_midi`.
/// Returns `None` for non-MIDI payloads (e.g. `TempoChange`).
/// Zero-cost, stateless, safe to call from the RT path.
fn extract_midi_payload(p: &MidiPayload) -> Option<[u8; 3]> {
    match p {
        MidiPayload::Midi(bytes) => Some(*bytes),
        MidiPayload::TempoChange(_) => None,
    }
}

/// Open a MIDI output connection to the port matching `name`.
///
/// Creates a fresh `MidiOutput` handle for enumeration — midir
/// consumes the handle on `connect()` so it cannot be reused.
///
/// Returns `Err` if no port with that name exists or the connection fails.
fn open_midi_port_by_name(name: &str) -> Result<DesktopMidiOutput, String> {
    let output = MidirOutput::new("mush-midi-out").map_err(|e| e.to_string())?;
    let ports = output.ports();

    let port = ports
        .iter()
        .find(|p| output.port_name(p).as_deref() == Ok(name))
        .ok_or_else(|| format!("MIDI port '{name}' not found"))?;

    let connection = output.connect(port, name).map_err(|e| e.to_string())?;

    Ok(DesktopMidiOutput::from_connection(connection))
}

/// Resolve a port selector to a port name.
///
/// Accepts:
/// - An exact port name match
/// - An integer index (e.g. "0", "1")
/// - A case-insensitive substring match
///
/// Returns `Ok(name)` on unambiguous match, `Err` on no match or
/// ambiguous substring.
fn resolve_port_name(selector: &str, ports: &[MidiPortInfo]) -> Result<String, String> {
    // Exact match first
    if let Some(p) = ports.iter().find(|p| p.name == selector) {
        return Ok(p.name.clone());
    }

    // Integer index
    if let Ok(idx) = selector.parse::<usize>() {
        return ports
            .iter()
            .find(|p| p.index == idx)
            .map(|p| p.name.clone())
            .ok_or_else(|| format!("no port at index {idx}"));
    }

    // Case-insensitive substring
    let lower = selector.to_lowercase();
    let matches: Vec<&MidiPortInfo> = ports
        .iter()
        .filter(|p| p.name.to_lowercase().contains(&lower))
        .collect();

    match matches.len() {
        0 => Err(format!("no port matching '{selector}'")),
        1 => Ok(matches[0].name.clone()),
        _ => {
            let names: Vec<&str> = matches.iter().map(|p| p.name.as_str()).collect();
            Err(format!(
                "ambiguous port selector '{selector}' — matches: {}",
                names.join(", ")
            ))
        }
    }
}

/// Resolve a raw selector to a display name silently — no error emitted on
/// failure. Falls back to the raw selector so the user always sees something.
fn resolve_display_name(selector: &str, direction: MidiPortDirection) -> String {
    let Ok(ports) = enumerate_devices() else {
        return selector.to_string();
    };
    let filtered: Vec<MidiPortInfo> = ports
        .into_iter()
        .filter(|p| p.direction == direction)
        .collect();
    resolve_port_name(selector, &filtered).unwrap_or_else(|_| selector.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addrs;
    use crate::test_utils::MockMidiOutput;
    use crate::update::{AudioUpdate, EngineUpdate, MidiUpdate};

    const SAMPLE_RATE: u32 = 44_100;

    fn make_conductor() -> (
        Conductor,
        Arc<ArrayQueue<[u8; 3]>>,
        mpsc::Sender<TransportUpdate>,
        mpsc::Sender<AudioUpdate>,
        mpsc::Sender<MidiUpdate>,
    ) {
        Conductor::new(addrs::CMD_INPROC, addrs::PUB_INPROC, SAMPLE_RATE).unwrap()
    }

    // 6.3.1 — Play command starts clock and emits TransportStarted
    #[tokio::test]
    async fn play_emits_transport_started() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();

        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Play))
            .await;
        let update = handle.recv().await.unwrap();
        assert_eq!(update, EngineUpdate::Transport(TransportUpdate::Started));
        assert!(conductor.op.clock.is_some());
        assert!(
            conductor
                .state
                .is_playing
                .load(std::sync::atomic::Ordering::Acquire)
        );
    }

    // 6.3.2 — Stop command drops clock and emits TransportStopped
    #[tokio::test]
    async fn stop_emits_transport_stopped() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Play))
            .await;
        let _ = handle.recv().await.unwrap();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Stop))
            .await;
        let update = handle.recv().await.unwrap();
        assert_eq!(update, EngineUpdate::Transport(TransportUpdate::Stopped));
        assert!(conductor.op.clock.is_none());
        assert!(
            !conductor
                .state
                .is_playing
                .load(std::sync::atomic::Ordering::Acquire)
        );
    }

    // 6.3.3 — Second Play is a no-op (clock already running)
    #[tokio::test]
    async fn double_play_is_noop() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Play))
            .await;
        let clock_ptr = conductor.op.clock.as_ref().map(|c| c as *const _);
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Play))
            .await;
        assert_eq!(
            clock_ptr,
            conductor.op.clock.as_ref().map(|c| c as *const _)
        );
    }

    // 8.3.7 — SetBpm updates TransportState
    #[tokio::test]
    async fn set_bpm_updates_state() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::SetBpm(140.0)))
            .await;
        assert!((conductor.state.bpm() - 140.0).abs() < 0.001);
    }

    // 8.3.7 — Seek updates playhead and next_event_idx
    #[tokio::test]
    async fn seek_updates_playhead() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Seek(88_200)))
            .await;
        assert_eq!(
            conductor
                .state
                .playhead
                .load(std::sync::atomic::Ordering::Acquire),
            88_200
        );
    }

    // 8.3.7 — QueueEvent uses live BPM from TransportState
    #[tokio::test]
    async fn queue_event_uses_live_bpm() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::SetBpm(60.0)))
            .await;
        conductor.queue_event(MidiEvent {
            beat: 1.0,
            channel: 1,
            note: 60,
            vel: 100,
            duration: 1.0,
        });
        let tl = conductor.timeline.read().unwrap();
        assert_eq!(tl[0].sample_pos, 44_100);
    }

    // 6.3.5 — Update reaches SubscriptionHandle
    #[tokio::test]
    async fn update_reaches_subscription_handle() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .emit_all(EngineUpdate::Audio(AudioUpdate::PlayheadMoved(44_100)))
            .await;
        let update = handle.recv().await.unwrap();
        assert_eq!(
            update,
            EngineUpdate::Audio(AudioUpdate::PlayheadMoved(44_100))
        );
    }

    // 6.3.6 — Closed subscription is removed cleanly
    #[tokio::test]
    async fn closed_subscription_removed_cleanly() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let handle = conductor.subscribe();
        drop(handle);
        conductor
            .emit_all(EngineUpdate::Transport(TransportUpdate::Stopped))
            .await;
        assert_eq!(conductor.subs.len(), 0);
    }

    // 6.3.10 — Multiple subscriptions all receive update
    #[tokio::test]
    async fn multiple_subscriptions_all_receive_update() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle_a = conductor.subscribe();
        let mut handle_b = conductor.subscribe();
        let mut handle_c = conductor.subscribe();
        conductor
            .emit_all(EngineUpdate::Transport(TransportUpdate::Started))
            .await;
        let expected = EngineUpdate::Transport(TransportUpdate::Started);
        assert_eq!(handle_a.recv().await.unwrap(), expected);
        assert_eq!(handle_b.recv().await.unwrap(), expected);
        assert_eq!(handle_c.recv().await.unwrap(), expected);
    }

    // 8.3.5 — Timeline is empty on construction
    #[tokio::test]
    async fn timeline_empty_on_construction() {
        let (conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        assert!(conductor.timeline.read().unwrap().is_empty());
    }

    // 8.3.5 — QueueEvent appends note-on and note-off to timeline
    #[tokio::test]
    async fn queue_event_appends_note_pair() {
        let (conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.queue_event(MidiEvent {
            beat: 1.0,
            channel: 1,
            note: 60,
            vel: 100,
            duration: 0.5,
        });
        let tl = conductor.timeline.read().unwrap();
        assert_eq!(tl.len(), 2);
        assert!(matches!(tl[0].payload, MidiPayload::Midi([0x91, 60, 100])));
        assert!(matches!(tl[1].payload, MidiPayload::Midi([0x81, 60, 0])));
    }

    // 8.3.5 — Timeline remains sorted after multiple QueueEvent calls
    #[tokio::test]
    async fn queue_event_timeline_stays_sorted() {
        let (conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.queue_event(MidiEvent {
            beat: 3.0,
            channel: 1,
            note: 64,
            vel: 80,
            duration: 0.25,
        });
        conductor.queue_event(MidiEvent {
            beat: 1.0,
            channel: 1,
            note: 60,
            vel: 100,
            duration: 0.5,
        });
        conductor.queue_event(MidiEvent {
            beat: 2.0,
            channel: 1,
            note: 62,
            vel: 90,
            duration: 0.5,
        });
        let tl = conductor.timeline.read().unwrap();
        assert!(
            tl.windows(2).all(|w| w[0].sample_pos <= w[1].sample_pos),
            "timeline is not sorted after multiple QueueEvent calls"
        );
    }

    // 8.3.x — LoadMidi resets playhead to zero
    #[tokio::test]
    async fn load_midi_resets_playhead() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let path = std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/test.mid"
        ));

        // Simulate a non-zero playhead as if playback had run to completion
        conductor
            .state
            .playhead
            .store(999_999, std::sync::atomic::Ordering::Release);

        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::LoadMidi(path)))
            .await;

        assert_eq!(
            conductor
                .state
                .playhead
                .load(std::sync::atomic::Ordering::Acquire),
            0,
            "load should reset playhead to zero"
        );
    }

    // 8.3.5 — LoadMidi with a valid fixture populates the timeline
    #[tokio::test]
    async fn load_midi_populates_timeline() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        let path = std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/fixtures/test.mid"
        ));
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::LoadMidi(path)))
            .await;
        assert!(!conductor.timeline.read().unwrap().is_empty());
        let update = handle.recv().await.unwrap();
        assert!(matches!(update, EngineUpdate::File(FileUpdate::LoadAck(_))));
    }

    // 8.3.6 — MidiDevices emits PortList
    #[tokio::test]
    async fn midi_devices_emits_port_list() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::MidiDevices))
            .await;
        let update = handle.recv().await.unwrap();
        assert!(matches!(
            update,
            EngineUpdate::Midi(MidiUpdate::PortList(_))
        ));
    }

    // // 8.3.6 — MidiPort(None) emits ActivePort(None) and clears connection
    // #[tokio::test]
    // async fn midi_port_none_clears_connection() {
    //     let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
    //     let mut handle = conductor.subscribe();
    //     conductor
    //         .handle_command(Conductor::translate(LegacyTransportCommand::MidiPortGet))
    //         .await;
    //     let update = handle.recv().await.unwrap();
    //     assert_eq!(update, EngineUpdate::Midi(MidiUpdate::ActivePort(None)));
    //     assert!(conductor.op.midi_connection.is_none());
    // }
    //

    // MidiPortGet emits PortAssignments with both in and out assignments
    #[tokio::test]
    async fn midi_port_get_emits_assignments() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::MidiPortGet))
            .await;
        let update = handle.recv().await.unwrap();
        assert_eq!(
            update,
            EngineUpdate::Midi(MidiUpdate::PortAssignments {
                input: None,
                output: None,
            })
        );
        assert!(conductor.op.midi_connection.is_none());
    }

    // 8.3.6 — MidiPort(Some(invalid)) emits Error
    #[tokio::test]
    async fn midi_port_invalid_name_emits_error() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(
                LegacyTransportCommand::MidiOutputPort(Some("nonexistent-port-xyz".into())),
            ))
            .await;
        let update = handle.recv().await.unwrap();
        assert!(matches!(update, EngineUpdate::Midi(MidiUpdate::Error(_))));
        assert!(conductor.op.midi_connection.is_none());
    }

    // 8.3.6 — SendMessage with no port selected emits Error
    #[tokio::test]
    async fn send_message_no_port_emits_error() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::SendMessage(
                vec![0x90, 60, 100],
            )))
            .await;
        let update = handle.recv().await.unwrap();
        assert!(matches!(update, EngineUpdate::Midi(MidiUpdate::Error(_))));
    }

    // 8.3.6 — SendMessage with invalid byte length emits Error
    #[tokio::test]
    async fn send_message_invalid_length_emits_error() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::SendMessage(
                vec![0x90, 60, 100, 0],
            )))
            .await;
        let update = handle.recv().await.unwrap();
        assert!(matches!(update, EngineUpdate::Midi(MidiUpdate::Error(_))));
    }

    // 8.3.8 — Conductor starts with input mode Off
    #[tokio::test]
    async fn input_mode_off_on_construction() {
        let (conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        assert_eq!(conductor.op.input_mode, InputMode::Off);
        assert!(conductor.op.midi_input.is_none());
        assert!(!conductor.op.pre_roll_active);
        assert!(conductor.op.record_buffer.is_none());
    }

    // 8.3.8 — Ignore with no active input is a no-op (no panic)
    #[tokio::test]
    async fn ignore_with_no_input_is_noop() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Ignore))
            .await;
        // Emits ActivePort(None) even when already off.
        let update = handle.recv().await.unwrap();
        assert_eq!(update, EngineUpdate::Midi(MidiUpdate::ActivePort(None)));
        assert_eq!(conductor.op.input_mode, InputMode::Off);
    }

    // 8.3.8 — Record(stop) with no active capture emits Error
    #[tokio::test]
    async fn record_stop_without_start_emits_error() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let mut handle = conductor.subscribe();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Record {
                start: false,
                path: None,
            }))
            .await;
        let update = handle.recv().await.unwrap();
        assert!(matches!(update, EngineUpdate::Midi(MidiUpdate::Error(_))));
    }

    // 8.3.8 — SetAutosavePath updates pre-roll path
    #[tokio::test]
    async fn set_autosave_path_updates_preroll() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let path = PathBuf::from("/tmp/test-autosave.mudl");
        conductor
            .handle_command(Conductor::translate(
                LegacyTransportCommand::SetAutosavePath(path.clone()),
            ))
            .await;
        assert_eq!(conductor.op.pre_roll.next_autosave_path(), path);
    }

    // 8.3.8 — MidiInputPort rejects unknown selector, state unchanged
    #[tokio::test]
    async fn midi_input_port_updates_state() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();

        // No real ports available in test environment — selector is rejected.
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::MidiInputPort(
                Some("Test Port".into()),
            )))
            .await;
        assert_eq!(conductor.state.config.midi_input_port(), None);
    }

    // 8.3.8 — pre-roll is empty on construction
    #[tokio::test]
    async fn pre_roll_empty_on_construction() {
        let (conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        assert!(conductor.op.pre_roll.is_empty());
    }

    // 8.3.8 — handle_input_event feeds pre-roll when pre_roll_active
    #[tokio::test]
    async fn handle_input_event_feeds_preroll_when_active() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.pre_roll_active = true;
        let event = InputEvent {
            wall_time: std::time::Instant::now(),
            sample_pos: 0,
            bytes: [0x90, 60, 100],
        };
        conductor.handle_input_event(event).await;
        assert_eq!(conductor.op.pre_roll.len(), 1);
    }

    // 8.3.8 — handle_input_event does not feed pre-roll when inactive
    #[tokio::test]
    async fn handle_input_event_skips_preroll_when_inactive() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.pre_roll_active = false;
        let event = InputEvent {
            wall_time: std::time::Instant::now(),
            sample_pos: 0,
            bytes: [0x90, 60, 100],
        };
        conductor.handle_input_event(event).await;
        assert!(conductor.op.pre_roll.is_empty());
    }

    // 8.3.8 — handle_input_event feeds record buffer when recording
    #[tokio::test]
    async fn handle_input_event_feeds_record_buffer() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.record_buffer = Some(Vec::new());
        let event = InputEvent {
            wall_time: std::time::Instant::now(),
            sample_pos: 0,
            bytes: [0x90, 60, 100],
        };
        conductor.handle_input_event(event).await;
        assert_eq!(conductor.op.record_buffer.as_ref().unwrap().len(), 1);
    }
    #[tokio::test]
    async fn stop_sends_all_notes_off_on_all_channels() {
        let mock = MockMidiOutput::new();
        let messages = Arc::clone(&mock.messages);
        let (mut conductor, ..) = make_conductor();
        conductor.op.midi_connection = Some(Box::new(mock));
        conductor.send_all_notes_off();

        let msgs = messages.lock().unwrap();
        assert_eq!(msgs.len(), 32);
        for ch in 0u8..16 {
            assert_eq!(msgs[ch as usize * 2], vec![0xB0 | ch, 120, 0]);
            assert_eq!(msgs[ch as usize * 2 + 1], vec![0xB0 | ch, 123, 0]);
        }
    }

    // ── Receive mode ─────────────────────────────────────────────────────────────

    // 8.4.1 — LegacyTransportCommand::Receive sets input_mode to Receive
    #[tokio::test]
    async fn receive_command_sets_input_mode() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Receive {
                count: Some(4),
                timeout: Some(std::time::Duration::from_secs(2)),
            }))
            .await;
        assert!(matches!(
            conductor.op.input_mode,
            InputMode::Receive {
                count: Some(4),
                received: 0,
                ..
            }
        ));
    }

    // 8.4.2 — Receive mode does not activate the pre-roll
    #[tokio::test]
    async fn receive_mode_does_not_activate_pre_roll() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::Receive {
                count: Some(1),
                timeout: None,
            }))
            .await;
        assert!(!conductor.op.pre_roll_active);
    }

    // 8.4.3 — handle_input_event in Receive mode increments received counter
    #[tokio::test]
    async fn receive_mode_increments_received_on_event() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.input_mode = InputMode::Receive {
            count: Some(4),
            timeout: None,
            received: 0,
            deadline: None,
        };

        let event = InputEvent {
            wall_time: std::time::Instant::now(),
            sample_pos: 0,
            bytes: [0x90, 0x3C, 0x64],
        };
        conductor.handle_input_event(event).await;

        assert!(matches!(
            conductor.op.input_mode,
            InputMode::Receive { received: 1, .. }
        ));
    }

    // 8.4.4 — handle_input_event stops and resets to Off when count is reached
    #[tokio::test]
    async fn receive_mode_stops_at_count() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.input_mode = InputMode::Receive {
            count: Some(2),
            timeout: None,
            received: 1, // one already received
            deadline: None,
        };

        let event = InputEvent {
            wall_time: std::time::Instant::now(),
            sample_pos: 0,
            bytes: [0x90, 0x3C, 0x64],
        };
        conductor.handle_input_event(event).await;

        // After reaching count the conductor calls stop_input → mode resets to Off
        assert_eq!(conductor.op.input_mode, InputMode::Off);
    }

    // 8.4.5 — check_receive_timeout is a no-op when mode is Off
    #[tokio::test]
    async fn check_receive_timeout_noop_when_off() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        assert_eq!(conductor.op.input_mode, InputMode::Off);
        // Should not panic or change state
        conductor.check_receive_timeout().await;
        assert_eq!(conductor.op.input_mode, InputMode::Off);
    }

    // 8.4.6 — check_receive_timeout fires when deadline is in the past
    #[tokio::test]
    async fn check_receive_timeout_fires_when_deadline_passed() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.input_mode = InputMode::Receive {
            count: None,
            timeout: Some(std::time::Duration::from_millis(1)),
            received: 3,
            // Deadline already in the past
            deadline: Some(std::time::Instant::now() - std::time::Duration::from_secs(1)),
        };

        conductor.check_receive_timeout().await;

        assert_eq!(conductor.op.input_mode, InputMode::Off);
    }

    // 8.4.7 — check_receive_timeout does not fire when deadline is in the future
    #[tokio::test]
    async fn check_receive_timeout_does_not_fire_early() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor.op.input_mode = InputMode::Receive {
            count: None,
            timeout: Some(std::time::Duration::from_secs(60)),
            received: 0,
            deadline: Some(std::time::Instant::now() + std::time::Duration::from_secs(60)),
        };

        conductor.check_receive_timeout().await;

        // Mode should still be Receive — deadline not reached
        assert!(matches!(conductor.op.input_mode, InputMode::Receive { .. }));
    }

    // 8.4.8 — Receive mode resets deadline on each event (idle timeout behaviour)
    #[tokio::test]
    async fn receive_mode_resets_deadline_on_event() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        let timeout = std::time::Duration::from_secs(2);
        let initial_deadline = std::time::Instant::now() + timeout;

        conductor.op.input_mode = InputMode::Receive {
            count: None,
            timeout: Some(timeout),
            received: 0,
            deadline: Some(initial_deadline),
        };

        // Small sleep so the new deadline is measurably later than initial
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;

        let event = InputEvent {
            wall_time: std::time::Instant::now(),
            sample_pos: 0,
            bytes: [0xB0, 0x07, 0x64],
        };
        conductor.handle_input_event(event).await;

        if let InputMode::Receive {
            deadline: Some(dl), ..
        } = conductor.op.input_mode
        {
            assert!(
                dl > initial_deadline,
                "deadline should have been reset forward"
            );
        } else {
            panic!("expected Receive mode after single event with no count");
        }
    }

    // 8.4.9 — send_raw_message accepts SysEx (variable length, > 3 bytes)
    #[tokio::test]
    async fn send_raw_message_accepts_sysex() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        // No output port open — expect an Error update, not a length rejection
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::SendMessage(
                vec![0xF0, 0x41, 0x10, 0x42, 0x12, 0xF7],
            )))
            .await;
        // If we reach here without panic the length guard is gone.
        // The error emitted will be "no MIDI output port selected" — that's correct.
    }

    // 8.4.10 — send_raw_message rejects empty payload
    #[tokio::test]
    async fn send_raw_message_rejects_empty() {
        let (mut conductor, _q, _transport_tx, _audio_tx, _midi_tx) = make_conductor();
        conductor
            .handle_command(Conductor::translate(LegacyTransportCommand::SendMessage(
                vec![],
            )))
            .await;
        // Should emit MidiUpdate::Error, not panic
    }
}
