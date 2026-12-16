use crate::audio::types::AudioSystemInfo;
use crate::midi::types::MidiPortInfo;
use serde::{Deserialize, Serialize};

/// Updates emitted by the Transport engine.
/// The Transport engine is the single source of truth for clock state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TransportUpdate {
    /// Transport started playing.
    Started,

    /// Transport stopped.
    Stopped,

    /// Transport mode changed — playing, recording, stopped, BPM.
    /// Emitted on discrete state transitions only — not at audio-callback rate.
    /// Intentionally a snapshot so the live view TUI can redraw the header
    /// from a single message without assembling state from multiple streams.
    Status(TransportStatus),
}

/// Snapshot of transport state for display purposes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TransportStatus {
    pub is_playing: bool,
    pub is_recording: bool,
    /// Current BPM, derived from `bpm_milli / 1000.0`.
    pub bpm: f64,
}

/// Updates emitted by the MIDI engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum MidiUpdate {
    /// A MIDI event was dispatched to the output port.
    EventDispatched { channel: u8, note: u8, vel: u8 },

    /// Response to `MidiCommand::PortList`.
    /// Formatted string at v1.0 — retire when frontends use `ActivePort`.
    PortList(Vec<MidiPortInfo>),

    /// Response to `MidiCommand::PortGetOut` / `MidiCommand::PortGetIn`.
    /// Returns current input and output assignments together.
    /// `None` in either field — no port selected for that direction.
    PortAssignments {
        input: Option<String>,
        output: Option<String>,
    },

    /// Response to `MidiCommand::PortSetOut`.
    /// `None` — no port selected; first available is in use.
    /// `Some(name)` — this port is currently active.
    ActivePort(Option<String>),

    /// Response to `MidiCommand::PortSetIn`.
    /// `None` — input port cleared.
    /// `Some(name)` — this input port is now active.
    ActiveInputPort(Option<String>),

    /// Capture started successfully — MIDI input is now open and recording.
    RecordStarted,

    /// Capture stopped and the recording was saved successfully.
    /// Payload is the absolute path as a display string and event count.
    RecordSaved(String, usize),

    /// Capture stopped but no events were recorded — nothing written.
    RecordEmpty,

    /// A raw MIDI message was received on the input port during a `Receive` session.
    /// `data` is the complete message bytes.
    /// `timestamp` is microseconds since the session started.
    MessageReceived { data: Vec<u8>, timestamp: u64 },

    /// Acknowledgement that a `Receive` session completed.
    /// Payload is the number of messages captured.
    ReceiveComplete(usize),

    /// A non-fatal error from the MIDI subsystem.
    Error(String),
}

/// Updates emitted by the Audio engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum AudioUpdate {
    /// Playhead advanced to this sample position.
    /// Emitted periodically — not on every buffer.
    PlayheadMoved(u64),

    /// Response to `AudioCommand::DeviceList`.
    /// Formatted string at v1.0 — retire when frontends use `ActiveDevice`.
    DeviceList(AudioSystemInfo),

    /// Response to `AudioCommand::HostList`.
    HostList(Vec<String>),

    /// Response to `AudioCommand::HostGet` / `AudioCommand::HostSet`.
    /// `None` — no host selected; platform default is in use.
    /// `Some(name)` — this host is currently active.
    ActiveHost(Option<String>),

    /// Response to `AudioCommand::DeviceGet` / `AudioCommand::DeviceSet`.
    /// `None` — no device selected; host default is in use.
    /// `Some(name)` — this device is currently active.
    ActiveDevice(Option<String>),

    /// A non-fatal error from the audio subsystem.
    Error(String),
}

/// Updates emitted by the File engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FileUpdate {
    /// Acknowledgement that a file was saved successfully.
    /// Payload is the path as a display string.
    SaveAck(String),

    /// Acknowledgement that a `.mid` or `.mudl` file was loaded successfully.
    /// Payload is the path as a display string.
    LoadAck(String),

    /// A non-fatal error from the file subsystem.
    Error(String),
}

/// Updates emitted by the Ux engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum UxUpdate {
    /// Acknowledgement that a subscription was registered.
    Subscribed,

    /// Acknowledgement that a subscription was removed.
    Unsubscribed,

    /// Live view started successfully.
    LiveViewStarted,

    /// Live view stopped.
    LiveViewStopped,

    /// A non-fatal error from the Ux subsystem.
    Error(String),
}

/// The top-level update type flowing from engines to frontends.
/// Wraps per-engine update types so frontends receive a single stream
/// regardless of source.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum EngineUpdate {
    Transport(TransportUpdate),
    Midi(MidiUpdate),
    Audio(AudioUpdate),
    File(FileUpdate),
    Ux(UxUpdate),
}
